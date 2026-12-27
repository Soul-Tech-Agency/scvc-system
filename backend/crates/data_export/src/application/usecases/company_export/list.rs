use std::sync::Arc;

use chrono::Utc;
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
            .list_of_downloader(user_id, &page)
            .await?;
        let now = Utc::now();

        Ok(ListCompanyExportsResponse {
            data: exports
                .items
                .into_iter()
                .map(|export| export.seen_at(now))
                .collect(),
            meta: PageMeta::new(&page, exports.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, TimeDelta};
    use shared_kernel::{CallerKind, DomainError};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::application::usecases::company_export::fixtures::user;
    use crate::enterprise::entities::company_export::tests::{
        file_of, ready_at, ready_with_owners,
    };
    use crate::enterprise::entities::company_export::{CompanyExport, NewCompanyExport};
    use crate::enterprise::value_objects::company_export::export_status::ExportStatus;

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

    fn ready_at_of(user_id: Uuid, at: DateTime<Utc>) -> CompanyExport {
        let mut export = requested_by(user_id);
        let file = file_of(&export);
        export.mark_ready(file, at).unwrap();
        export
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
    async fn another_owner_sees_the_export_of_his_company_only() {
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let his = ready_with_owners(&[ana, bruno], Utc::now());
        let not_his = ready_with_owners(&[ana, Uuid::now_v7()], Utc::now());
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![
            his.clone(),
            not_his,
        ]));

        let response = ListCompanyExportsUseCase::new(repository)
            .handle(&user(bruno), request(None, None))
            .await
            .unwrap();

        assert_eq!(response.data, [his]);
        assert_eq!(response.meta.total, 1);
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

    async fn listed(export: &CompanyExport) -> CompanyExport {
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![export.clone()]));

        let response = ListCompanyExportsUseCase::new(repository)
            .handle(&user(export.requested_by()), request(None, None))
            .await
            .unwrap();

        response.data[0].clone()
    }

    #[tokio::test]
    async fn a_ready_export_past_its_expires_at_lists_as_expired_before_the_job_runs() {
        let export = ready_at(Utc::now() - TimeDelta::days(31));
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![export.clone()]));

        let response = ListCompanyExportsUseCase::new(repository.clone())
            .handle(&user(export.requested_by()), request(None, None))
            .await
            .unwrap();

        let listed = &response.data[0];
        assert_eq!(listed.status(), ExportStatus::Expired);
        assert_eq!(listed.file(), None);
        assert_eq!(listed.ready_at(), export.ready_at());
        assert_eq!(listed.expires_at(), export.expires_at());
        assert_eq!(repository.find(export.id()), Some(export));
    }

    #[tokio::test]
    async fn a_ready_export_lists_as_expired_once_its_30_days_pass_to_the_instant() {
        let export = ready_at(Utc::now() - TimeDelta::days(30));

        assert_eq!(listed(&export).await.status(), ExportStatus::Expired);
    }

    #[tokio::test]
    async fn a_ready_export_not_yet_expired_still_lists_as_ready_with_its_file() {
        let export = ready_at(Utc::now() - TimeDelta::days(29));

        assert_eq!(listed(&export).await, export);
    }

    #[tokio::test]
    async fn answers_each_export_as_it_is_now_keeping_the_newest_first_order() {
        let (now, ana) = (Utc::now(), Uuid::now_v7());
        let building = requested_by(ana);
        let fresh = ready_at_of(ana, now - TimeDelta::days(1));
        let stale = ready_at_of(ana, now - TimeDelta::days(31));
        let mut expired = ready_at_of(ana, now - TimeDelta::days(31));
        expired.expire().unwrap();
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![
            building.clone(),
            fresh.clone(),
            stale.clone(),
            expired.clone(),
        ]));

        let response = ListCompanyExportsUseCase::new(repository)
            .handle(&user(ana), request(None, None))
            .await
            .unwrap();

        let answered: Vec<(Uuid, ExportStatus, bool)> = response
            .data
            .iter()
            .map(|export| (export.id(), export.status(), export.file().is_some()))
            .collect();
        assert_eq!(
            answered,
            [
                (expired.id(), ExportStatus::Expired, false),
                (stale.id(), ExportStatus::Expired, false),
                (fresh.id(), ExportStatus::Ready, true),
                (building.id(), ExportStatus::Building, false),
            ]
        );
        assert_eq!(response.meta.total, 4);
    }

    #[tokio::test]
    async fn a_stale_export_on_a_later_page_is_answered_expired_too() {
        let (now, ana) = (Utc::now(), Uuid::now_v7());
        let oldest_and_stale = ready_at_of(ana, now - TimeDelta::days(31));
        let others = [requested_by(ana), requested_by(ana)];
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![
            oldest_and_stale.clone(),
            others[0].clone(),
            others[1].clone(),
        ]));

        let response = ListCompanyExportsUseCase::new(repository)
            .handle(&user(ana), request(Some(2), Some(2)))
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.data[0].id(), oldest_and_stale.id());
        assert_eq!(response.data[0].status(), ExportStatus::Expired);
        assert_eq!(response.meta.total, 3);
    }

    #[tokio::test]
    async fn answering_a_stale_export_as_expired_saves_nothing() {
        let ana = Uuid::now_v7();
        let stale = ready_at_of(ana, Utc::now() - TimeDelta::days(31));
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![stale.clone()]));

        ListCompanyExportsUseCase::new(repository.clone())
            .handle(&user(ana), request(None, None))
            .await
            .unwrap();

        assert_eq!(repository.all(), std::slice::from_ref(&stale));
        assert_eq!(
            repository.find(stale.id()).unwrap().status(),
            ExportStatus::Ready
        );
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn another_users_stale_export_is_not_listed() {
        let stale = ready_at_of(Uuid::now_v7(), Utc::now() - TimeDelta::days(31));
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![stale]));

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
