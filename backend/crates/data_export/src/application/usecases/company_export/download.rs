use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::enterprise::entities::company_export::CompanyExport;
use shared_kernel::storage::{FileStorage, StoredFile};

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
            .find_of_downloader(user_id, request.id)
            .await?
            .filter(|export| export.is_downloadable_by(user_id, Utc::now()))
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
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::application::usecases::company_export::fixtures::user;
    use crate::enterprise::entities::company_export::tests::{
        building, ready_at, ready_with_owners, record,
    };
    use shared_kernel::storage::InMemoryFileStorage;

    const ZIP: &[u8] = b"PK\x03\x04 the zip";

    fn usecase(export: &CompanyExport) -> DownloadCompanyExportUseCase {
        DownloadCompanyExportUseCase::new(
            Arc::new(FakeCompanyExportRepository::with(vec![export.clone()])),
            Arc::new(InMemoryFileStorage::with(&export.storage_key(), ZIP)),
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
    async fn every_owner_of_the_list_downloads_it_and_anyone_else_gets_not_found() {
        let (requester, owner, member) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let export = ready_with_owners(&[requester, owner], Utc::now());

        for user_id in [requester, owner] {
            assert!(download(&export, &user(user_id)).await.is_ok());
        }
        assert!(not_found(download(&export, &user(member)).await));
    }

    #[tokio::test]
    async fn an_owner_of_one_company_does_not_download_the_file_of_another() {
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let first = ready_with_owners(&[Uuid::now_v7(), ana], Utc::now());
        let second = ready_with_owners(&[Uuid::now_v7(), bruno], Utc::now());

        assert!(download(&first, &user(ana)).await.is_ok());
        assert!(download(&second, &user(bruno)).await.is_ok());
        assert!(not_found(download(&second, &user(ana)).await));
        assert!(not_found(download(&first, &user(bruno)).await));
    }

    #[tokio::test]
    async fn another_owner_loses_it_after_30_days_too() {
        let (requester, owner) = (Uuid::now_v7(), Uuid::now_v7());
        let now = Utc::now();
        let inside = now - TimeDelta::days(30) + TimeDelta::minutes(1);
        let last_day = ready_with_owners(&[requester, owner], inside);
        let past = ready_with_owners(&[requester, owner], now - TimeDelta::days(30));

        assert!(download(&last_day, &user(owner)).await.is_ok());
        assert!(not_found(download(&past, &user(owner)).await));
    }

    #[tokio::test]
    async fn a_purged_owner_gets_not_found_while_the_others_still_download_it() {
        let owners = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        for purged in owners {
            let mut export = ready_with_owners(&owners, Utc::now());
            export.mark_user_purged(purged, Utc::now());

            for owner in owners {
                let result = download(&export, &user(owner)).await;
                assert_eq!(not_found(result), owner == purged);
            }
        }
    }

    #[tokio::test]
    async fn an_owner_of_an_export_registered_before_the_rule_gets_not_found() {
        let (requester, owner) = (Uuid::now_v7(), Uuid::now_v7());
        let mut old = record(&ready_with_owners(&[requester, owner], Utc::now()));
        old.other_downloader_ids = Vec::new();
        let export = CompanyExport::restore(old).unwrap();

        assert!(download(&export, &user(requester)).await.is_ok());
        assert!(not_found(download(&export, &user(owner)).await));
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
        export.mark_user_purged(export.requested_by(), Utc::now());

        assert!(not_found(
            download(&export, &user(export.requested_by())).await
        ));
    }

    #[tokio::test]
    async fn a_file_missing_from_the_storage_is_not_found() {
        let export = ready_at(Utc::now());
        let usecase = DownloadCompanyExportUseCase::new(
            Arc::new(FakeCompanyExportRepository::with(vec![export.clone()])),
            Arc::new(InMemoryFileStorage::default()),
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
        let storage = Arc::new(InMemoryFileStorage::with(&export.storage_key(), ZIP));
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
    async fn the_storage_is_not_touched_for_anyone_without_access() {
        let export = ready_at(Utc::now());
        let storage = Arc::new(InMemoryFileStorage::with(&export.storage_key(), ZIP));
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
