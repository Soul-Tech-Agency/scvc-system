use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::file_storage::{FileStorage, StoredFile};
use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::enterprise::entities::company_export::CompanyExport;

pub struct DownloadCompanyExportRequest {
    pub id: Uuid,
}

pub struct DownloadedExport {
    pub export: CompanyExport,
    pub content: StoredFile,
}

pub struct DownloadCompanyExportResponse {
    pub data: DownloadedExport,
}

pub struct DownloadCompanyExportUseCase {
    company_export_repository: Arc<dyn CompanyExportRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl DownloadCompanyExportUseCase {
    pub fn new(
        company_export_repository: Arc<dyn CompanyExportRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            company_export_repository,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: DownloadCompanyExportRequest,
    ) -> Result<DownloadCompanyExportResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let export = self
            .company_export_repository
            .find_of_requester(user_id, request.id)
            .await?
            .filter(|export| export.is_downloadable_at(Utc::now()))
            .ok_or(UseCaseError::NotFound("company_export"))?;
        let key = export
            .file()
            .map(|file| file.key())
            .ok_or(UseCaseError::NotFound("company_export"))?;
        let content = self
            .file_storage
            .get(key)
            .await?
            .ok_or(UseCaseError::NotFound("company_export"))?;

        Ok(DownloadCompanyExportResponse {
            data: DownloadedExport { export, content },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use futures_util::StreamExt;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::gateways::fakes::file_storage::FakeFileStorage;
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::application::usecases::company_export::fixtures::user;
    use crate::enterprise::entities::company_export::tests::{building, ready_at};

    const ZIP: &[u8] = b"PK\x03\x04 the zip";

    fn usecase(export: &CompanyExport) -> DownloadCompanyExportUseCase {
        DownloadCompanyExportUseCase::new(
            Arc::new(FakeCompanyExportRepository::with(vec![export.clone()])),
            Arc::new(FakeFileStorage::with(&export.storage_key(), ZIP)),
        )
    }

    async fn download(
        export: &CompanyExport,
        caller: &Caller,
    ) -> Result<DownloadedExport, UseCaseError> {
        usecase(export)
            .handle(caller, DownloadCompanyExportRequest { id: export.id() })
            .await
            .map(|response| response.data)
    }

    fn not_found(result: Result<DownloadedExport, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::NotFound("company_export")))
    }

    #[tokio::test]
    async fn the_requester_gets_the_zip_with_its_name_and_size() {
        let export = ready_at(Utc::now());

        let downloaded = download(&export, &user(export.requested_by()))
            .await
            .unwrap();

        assert_eq!(downloaded.export, export);
        assert_eq!(
            downloaded.export.file().unwrap().name(),
            "Fazenda-Santa-Rita-11222333000181-2026-10-15.zip"
        );
        assert_eq!(downloaded.content.size_bytes, Some(ZIP.len() as u64));
        let mut bytes = Vec::new();
        let mut body = downloaded.content.body;
        while let Some(chunk) = body.next().await {
            bytes.extend_from_slice(&chunk.unwrap());
        }
        assert_eq!(bytes, ZIP);
    }

    #[tokio::test]
    async fn anyone_but_the_requester_gets_not_found() {
        let export = ready_at(Utc::now());
        let owner = export.owner_ids()[0];

        for user_id in [owner, Uuid::now_v7()] {
            assert!(not_found(download(&export, &user(user_id)).await));
        }
    }

    #[tokio::test]
    async fn an_export_still_building_is_not_found() {
        let export = building();

        assert!(not_found(
            download(&export, &user(export.requested_by())).await
        ));
    }

    #[tokio::test]
    async fn an_expired_export_is_not_found() {
        let mut export = ready_at(Utc::now() - TimeDelta::days(31));
        export.expire().unwrap();

        assert!(not_found(
            download(&export, &user(export.requested_by())).await
        ));
    }

    #[tokio::test]
    async fn after_30_days_it_is_not_found_even_before_the_expiry_job_runs() {
        let export = ready_at(Utc::now() - TimeDelta::days(30));

        assert!(not_found(
            download(&export, &user(export.requested_by())).await
        ));
    }

    #[tokio::test]
    async fn once_the_requester_is_purged_it_is_not_found_even_before_the_file_is_deleted() {
        let mut export = ready_at(Utc::now());
        export.mark_requester_purged(Utc::now());

        assert!(not_found(
            download(&export, &user(export.requested_by())).await
        ));
    }

    #[tokio::test]
    async fn a_file_missing_from_the_storage_is_not_found() {
        let export = ready_at(Utc::now());
        let usecase = DownloadCompanyExportUseCase::new(
            Arc::new(FakeCompanyExportRepository::with(vec![export.clone()])),
            Arc::new(FakeFileStorage::default()),
        );

        let result = usecase
            .handle(
                &user(export.requested_by()),
                DownloadCompanyExportRequest { id: export.id() },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("company_export"))
        ));
    }

    #[tokio::test]
    async fn an_anonymous_caller_must_log_in() {
        let export = ready_at(Utc::now());

        assert!(matches!(
            download(&export, &Caller::new(None, CallerKind::Anonymous)).await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn an_integration_key_is_refused() {
        let export = ready_at(Utc::now());

        assert!(matches!(
            download(
                &export,
                &Caller::new(None, CallerKind::Integration(Uuid::now_v7()))
            )
            .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn the_system_is_refused() {
        let export = ready_at(Utc::now());

        assert!(matches!(
            download(&export, &Caller::system(None)).await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn an_unknown_id_is_not_found() {
        let export = ready_at(Utc::now());
        let result = usecase(&export)
            .handle(
                &user(export.requested_by()),
                DownloadCompanyExportRequest { id: Uuid::now_v7() },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("company_export"))
        ));
    }

    #[tokio::test]
    async fn a_storage_failure_is_a_gateway_error_not_a_not_found() {
        let export = ready_at(Utc::now());
        let storage = Arc::new(FakeFileStorage::with(&export.storage_key(), ZIP));
        storage.fail_gets(true);
        let usecase = DownloadCompanyExportUseCase::new(
            Arc::new(FakeCompanyExportRepository::with(vec![export.clone()])),
            storage,
        );

        let result = usecase
            .handle(
                &user(export.requested_by()),
                DownloadCompanyExportRequest { id: export.id() },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
    }

    #[tokio::test]
    async fn the_storage_is_not_touched_for_anyone_but_the_requester() {
        let export = ready_at(Utc::now());
        let storage = Arc::new(FakeFileStorage::with(&export.storage_key(), ZIP));
        storage.fail_gets(true);
        let usecase = DownloadCompanyExportUseCase::new(
            Arc::new(FakeCompanyExportRepository::with(vec![export.clone()])),
            storage,
        );

        let result = usecase
            .handle(
                &user(Uuid::now_v7()),
                DownloadCompanyExportRequest { id: export.id() },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("company_export"))
        ));
    }
}
