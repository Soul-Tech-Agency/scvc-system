use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Actor, Caller, UseCaseError};
use tracing::Instrument;

use super::{expire_file, require_system};
use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::enterprise::entities::company_export::CompanyExport;
use shared_kernel::storage::FileStorage;

pub struct ExpireCompanyExportsRequest;

pub struct ExpireCompanyExportsResponse {
    pub data: Vec<CompanyExport>,
    /// Why the others are still there: one export's failure doesn't stop the rest.
    pub failures: Vec<UseCaseError>,
}

pub struct ExpireCompanyExportsUseCase {
    company_export_repository: Arc<dyn CompanyExportRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl ExpireCompanyExportsUseCase {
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
        _request: ExpireCompanyExportsRequest,
    ) -> Result<ExpireCompanyExportsResponse, UseCaseError> {
        require_system(caller)?;

        let now = Utc::now();
        let due = self
            .company_export_repository
            .list_due_for_expiry(now)
            .await?;
        let mut expired = Vec::with_capacity(due.len());
        let mut failures = Vec::new();
        for mut export in due
            .into_iter()
            .filter(|export| export.is_due_for_expiry_at(now))
        {
            let actor = Actor::system(caller.request_id(), export.company_id());
            let span = tracing::info_span!(
                "company_export",
                export_id = %export.id(),
                request_id = ?caller.request_id()
            );
            let result = expire_file(
                &actor,
                self.company_export_repository.as_ref(),
                self.file_storage.as_ref(),
                &mut export,
            )
            .instrument(span.clone())
            .await;
            match result {
                Ok(()) => expired.push(export),
                Err(error) => {
                    span.in_scope(|| {
                        tracing::error!(
                            export_id = %export.id(),
                            error = %error,
                            "the export could not be expired; the next run tries again"
                        );
                    });
                    failures.push(error);
                }
            }
        }

        Ok(ExpireCompanyExportsResponse {
            data: expired,
            failures,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::application::usecases::company_export::fixtures::not_system;
    use crate::enterprise::entities::company_export::tests::{
        building, ready_at, ready_with_owners,
    };
    use crate::enterprise::value_objects::company_export::export_status::ExportStatus;
    use shared_kernel::storage::InMemoryFileStorage;

    struct Setup {
        repository: Arc<FakeCompanyExportRepository>,
        storage: Arc<InMemoryFileStorage>,
    }

    impl Setup {
        fn new(exports: Vec<CompanyExport>) -> Self {
            let storage = InMemoryFileStorage::default();
            for export in &exports {
                if let Some(file) = export.file() {
                    storage.insert(file.key(), b"zip");
                }
            }
            Self {
                repository: Arc::new(FakeCompanyExportRepository::with(exports)),
                storage: Arc::new(storage),
            }
        }

        fn usecase(&self) -> ExpireCompanyExportsUseCase {
            ExpireCompanyExportsUseCase::new(self.repository.clone(), self.storage.clone())
        }

        async fn run(&self) -> Vec<CompanyExport> {
            self.usecase()
                .handle(&Caller::system(None), ExpireCompanyExportsRequest)
                .await
                .unwrap()
                .data
        }

        fn status_of(&self, export: &CompanyExport) -> ExportStatus {
            self.repository.find(export.id()).unwrap().status()
        }
    }

    #[tokio::test]
    async fn deletes_the_file_of_every_export_whose_30_days_passed_and_expires_it() {
        let now = Utc::now();
        let (first, second) = (
            ready_at(now - TimeDelta::days(31)),
            ready_at(now - TimeDelta::days(30) - TimeDelta::seconds(1)),
        );
        let setup = Setup::new(vec![first.clone(), second.clone()]);

        let expired = setup.run().await;

        assert_eq!(expired.len(), 2);
        assert!(expired.iter().all(|export| export.file().is_none()));
        assert_eq!(setup.status_of(&first), ExportStatus::Expired);
        assert_eq!(setup.status_of(&second), ExportStatus::Expired);
        assert!(setup.storage.keys().is_empty());
        let expired_row = setup.repository.find(first.id()).unwrap();
        assert_eq!(expired_row.ready_at(), first.ready_at());
        assert_eq!(expired_row.expires_at(), first.expires_at());
    }

    #[tokio::test]
    async fn keeps_the_exports_still_within_their_30_days_and_those_building() {
        let now = Utc::now();
        let (recent, waiting) = (ready_at(now - TimeDelta::days(29)), building());
        let setup = Setup::new(vec![recent.clone(), waiting.clone()]);

        let expired = setup.run().await;

        assert!(expired.is_empty());
        assert_eq!(setup.status_of(&recent), ExportStatus::Ready);
        assert_eq!(setup.status_of(&waiting), ExportStatus::Building);
        assert_eq!(setup.storage.keys(), [recent.storage_key()]);
        assert!(setup.repository.actions().is_empty());
    }

    #[tokio::test]
    async fn expires_at_once_a_ready_export_whose_requester_was_purged() {
        let mut export = ready_at(Utc::now());
        export.mark_user_purged(export.requested_by(), Utc::now());
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        assert_eq!(setup.status_of(&export), ExportStatus::Expired);
        assert!(setup.storage.keys().is_empty());
    }

    #[tokio::test]
    async fn keeps_the_file_of_a_purged_requester_while_another_owner_can_download_it() {
        let (requester, owner) = (Uuid::now_v7(), Uuid::now_v7());
        let mut export = ready_with_owners(&[requester, owner], Utc::now());
        export.mark_user_purged(requester, Utc::now());
        let setup = Setup::new(vec![export.clone()]);

        assert!(setup.run().await.is_empty());

        assert_eq!(setup.status_of(&export), ExportStatus::Ready);
        assert_eq!(setup.storage.keys(), [export.storage_key()]);
    }

    #[tokio::test]
    async fn records_one_expire_action_per_export_without_its_data() {
        let export = ready_at(Utc::now() - TimeDelta::days(31));
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        let actions = setup.repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "data_export.company_export.expire");
        assert_eq!(actions[0].entity_id, export.id());
        assert_eq!(actions[0].company_id, Some(export.company_id()));
        assert_eq!(actions[0].before.as_ref().unwrap()["size_bytes"], 2048);
        assert_eq!(actions[0].after.as_ref().unwrap()["status"], "expired");
        assert_eq!(
            actions[0].after.as_ref().unwrap()["size_bytes"],
            serde_json::Value::Null
        );
    }

    #[tokio::test]
    async fn the_expire_action_is_the_systems_and_names_the_requester_as_the_subject() {
        let export = ready_at(Utc::now() - TimeDelta::days(31));
        let setup = Setup::new(vec![export.clone()]);

        setup.run().await;

        let action = &setup.repository.actions()[0];
        assert_eq!(action.actor, shared_kernel::CallerKind::System);
        assert_eq!(action.subject_ids, [export.requested_by()]);
        assert!(action.personal_fields.is_empty());
        let text = serde_json::to_string(action).unwrap();
        assert!(!text.contains(".zip"));
        assert!(!text.contains("company-exports/"));
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_deleted_stays_ready_for_the_next_run() {
        let export = ready_at(Utc::now() - TimeDelta::days(31));
        let setup = Setup::new(vec![export.clone()]);
        setup.storage.fail_deletes(true);

        let expired = setup.run().await;

        assert!(expired.is_empty());
        assert_eq!(setup.status_of(&export), ExportStatus::Ready);
        setup.storage.fail_deletes(false);

        let expired = setup.run().await;

        assert_eq!(expired.len(), 1);
        assert_eq!(setup.status_of(&export), ExportStatus::Expired);
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_deleted_does_not_stop_the_others() {
        let now = Utc::now();
        let (stuck, fine) = (
            ready_at(now - TimeDelta::days(31)),
            ready_at(now - TimeDelta::days(32)),
        );
        let setup = Setup::new(vec![stuck.clone(), fine.clone()]);
        setup.storage.fail_deletes_of(&stuck.storage_key(), true);

        let expired = setup.run().await;

        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].id(), fine.id());
        assert_eq!(setup.status_of(&stuck), ExportStatus::Ready);
        assert_eq!(setup.status_of(&fine), ExportStatus::Expired);
        assert_eq!(setup.storage.keys(), [stuck.storage_key()]);
        assert_eq!(setup.repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_repository_error_on_one_export_does_not_stop_the_others() {
        let now = Utc::now();
        let (broken, fine) = (
            ready_at(now - TimeDelta::days(32)),
            ready_at(now - TimeDelta::days(31)),
        );
        let setup = Setup::new(vec![broken.clone(), fine.clone()]);
        setup.repository.fail_saves_of(broken.id());

        let expired = setup.run().await;

        assert_eq!(
            expired.iter().map(CompanyExport::id).collect::<Vec<_>>(),
            [fine.id()]
        );
        assert_eq!(setup.status_of(&broken), ExportStatus::Ready);
        assert_eq!(setup.status_of(&fine), ExportStatus::Expired);
        assert_eq!(setup.repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_second_run_finds_nothing_left_to_expire() {
        let export = ready_at(Utc::now() - TimeDelta::days(31));
        let setup = Setup::new(vec![export.clone()]);
        setup.run().await;

        let expired = setup.run().await;

        assert!(expired.is_empty());
        assert_eq!(setup.repository.actions().len(), 1);
        assert_eq!(setup.storage.deleted(), [export.storage_key()]);
    }

    #[tokio::test]
    async fn the_exports_of_a_purged_requester_and_those_past_30_days_expire_together() {
        let now = Utc::now();
        let mut purged = ready_at(now);
        purged.mark_user_purged(purged.requested_by(), now);
        let old = ready_at(now - TimeDelta::days(45));
        let fresh = ready_at(now - TimeDelta::days(1));
        let setup = Setup::new(vec![purged.clone(), old.clone(), fresh.clone()]);

        let expired = setup.run().await;

        assert_eq!(expired.len(), 2);
        assert_eq!(setup.status_of(&purged), ExportStatus::Expired);
        assert_eq!(setup.status_of(&old), ExportStatus::Expired);
        assert_eq!(setup.status_of(&fresh), ExportStatus::Ready);
        assert_eq!(setup.storage.keys(), [fresh.storage_key()]);
    }

    #[tokio::test]
    async fn only_the_system_expires_exports() {
        let export = ready_at(Utc::now() - TimeDelta::days(31));
        let setup = Setup::new(vec![export.clone()]);

        for caller in not_system() {
            let result = setup
                .usecase()
                .handle(&caller, ExpireCompanyExportsRequest)
                .await;

            assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        }
        assert_eq!(setup.status_of(&export), ExportStatus::Ready);
    }
}
