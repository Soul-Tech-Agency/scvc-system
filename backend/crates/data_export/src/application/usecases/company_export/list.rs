use std::sync::Arc;

use shared_kernel::{Caller, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::enterprise::entities::company_export::CompanyExport;

pub struct ListCompanyExportsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListCompanyExportsResponse {
    pub data: Vec<CompanyExport>,
    pub meta: PageMeta,
}

pub struct ListCompanyExportsUseCase {
    company_export_repository: Arc<dyn CompanyExportRepository>,
}

impl ListCompanyExportsUseCase {
    pub fn new(company_export_repository: Arc<dyn CompanyExportRepository>) -> Self {
        Self {
            company_export_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ListCompanyExportsRequest,
    ) -> Result<ListCompanyExportsResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let page = PageRequest::new(request.page, request.per_page)?;

        let exports = self
            .company_export_repository
            .list_of_requester(user_id, &page)
            .await?;

        Ok(ListCompanyExportsResponse {
            data: exports.items,
            meta: PageMeta::new(&page, exports.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{CallerKind, DomainError};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::application::usecases::company_export::fixtures::user;
    use crate::enterprise::entities::company_export::{CompanyExport, NewCompanyExport};

    fn requested_by(user_id: Uuid) -> CompanyExport {
        CompanyExport::new(NewCompanyExport {
            company_id: Uuid::now_v7(),
            purge_request_id: Uuid::now_v7(),
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by: user_id,
            owner_ids: vec![user_id],
        })
        .unwrap()
    }

    fn request(page: Option<u32>, per_page: Option<u32>) -> ListCompanyExportsRequest {
        ListCompanyExportsRequest { page, per_page }
    }

    #[tokio::test]
    async fn lists_only_the_exports_the_user_asked_for_newest_first() {
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let (older, other, newer) = (requested_by(ana), requested_by(bruno), requested_by(ana));
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![
            older.clone(),
            other,
            newer.clone(),
        ]));

        let response = ListCompanyExportsUseCase::new(repository)
            .handle(&user(ana), request(None, None))
            .await
            .unwrap();

        assert_eq!(response.data, [newer, older]);
        assert_eq!(response.meta.total, 2);
        assert_eq!(response.meta.page, 1);
        assert_eq!(response.meta.per_page, 20);
    }

    #[tokio::test]
    async fn pages_through_the_exports() {
        let ana = Uuid::now_v7();
        let exports: Vec<CompanyExport> = (0..3).map(|_| requested_by(ana)).collect();
        let repository = Arc::new(FakeCompanyExportRepository::with(exports.clone()));

        let response = ListCompanyExportsUseCase::new(repository)
            .handle(&user(ana), request(Some(2), Some(2)))
            .await
            .unwrap();

        assert_eq!(response.data, [exports[0].clone()]);
        assert_eq!(response.meta.total, 3);
    }

    #[tokio::test]
    async fn another_user_sees_none_of_them() {
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![requested_by(
            Uuid::now_v7(),
        )]));

        let response = ListCompanyExportsUseCase::new(repository)
            .handle(&user(Uuid::now_v7()), request(None, None))
            .await
            .unwrap();

        assert!(response.data.is_empty());
        assert_eq!(response.meta.total, 0);
    }

    #[tokio::test]
    async fn an_anonymous_caller_must_log_in() {
        let result =
            ListCompanyExportsUseCase::new(Arc::new(FakeCompanyExportRepository::default()))
                .handle(
                    &Caller::new(None, CallerKind::Anonymous),
                    request(None, None),
                )
                .await;

        assert!(matches!(result, Err(UseCaseError::Unauthenticated)));
    }

    #[tokio::test]
    async fn an_integration_key_or_the_system_is_refused() {
        let usecase =
            ListCompanyExportsUseCase::new(Arc::new(FakeCompanyExportRepository::default()));

        for caller in [
            Caller::new(None, CallerKind::Integration(Uuid::now_v7())),
            Caller::system(None),
        ] {
            assert!(matches!(
                usecase.handle(&caller, request(None, None)).await,
                Err(UseCaseError::Forbidden("user"))
            ));
        }
    }

    #[tokio::test]
    async fn rejects_an_invalid_page() {
        let result =
            ListCompanyExportsUseCase::new(Arc::new(FakeCompanyExportRepository::default()))
                .handle(&user(Uuid::now_v7()), request(Some(1), Some(101)))
                .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid { .. }))
        ));
    }
}
