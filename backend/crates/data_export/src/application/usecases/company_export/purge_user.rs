use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::require_system;
use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::enterprise::entities::company_export::CompanyExport;
use shared_kernel::storage::FileStorage;

pub struct PurgeUserExportsRequest {
    pub user_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct PurgeUserExportsResponse {
    pub data: Vec<CompanyExport>,
}

pub struct PurgeUserExportsUseCase {
    company_export_repository: Arc<dyn CompanyExportRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl PurgeUserExportsUseCase {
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
        request: PurgeUserExportsRequest,
    ) -> Result<PurgeUserExportsResponse, UseCaseError> {
        require_system(caller)?;

        let active = self
            .company_export_repository
            .list_active_of_downloader(request.user_id)
            .await?;
        if active.is_empty() {
            self.company_export_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeUserExportsResponse { data: Vec::new() });
        }

        let purged_at = Utc::now();
        let mut expired = Vec::new();
        let mut kept = 0;
        let mut exports = Vec::with_capacity(active.len());
        for mut export in active {
            export.mark_user_purged(request.user_id, purged_at);
            if let Some(file) = export.file() {
                if export.has_no_downloaders() {
                    self.file_storage.delete(file.key()).await?;
                    expired.push(export.id());
                    export.expire()?;
                } else {
                    kept += 1;
                }
            }
            exports.push(export);
        }

        let action =
            ActionPerformed::new(caller, "data_export.user_purged", "user", request.user_id)
                .after(json!({
                    "expired": expired.len(),
                    "building": exports.len() - expired.len() - kept,
                    "kept": kept,
                }))
                .subject_ids([request.user_id]);
        let purged = self
            .company_export_repository
            .purge_user(
                request.user_id,
                &expired,
                purged_at,
                &action,
                &request.inbox,
            )
            .await?;

        Ok(PurgeUserExportsResponse {
            data: if purged { exports } else { Vec::new() },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::application::usecases::company_export::fixtures::{inbox, not_system};
    use crate::enterprise::entities::company_export::tests::{
        building, building_with_owners, ready_at, ready_with_owners,
    };
    use crate::enterprise::entities::company_export::{CompanyExport, NewCompanyExport};
    use crate::enterprise::value_objects::company_export::export_status::ExportStatus;
    use shared_kernel::storage::InMemoryFileStorage;

    const SUBSCRIBER: &str = "data_export.UserPurged";

    fn of(user_id: Uuid, export: CompanyExport) -> CompanyExport {
        let mut owned = CompanyExport::new(NewCompanyExport {
            company_id: export.company_id(),
            purge_request_id: Uuid::now_v7(),
            company_name: export.company_name().to_string(),
            requested_by: user_id,
            owner_ids: vec![user_id],
        })
        .unwrap();
        if let Some(file) = export.file() {
            let file =
                crate::enterprise::value_objects::company_export::export_file::ExportFile::new(
                    owned.storage_key(),
                    file.name(),
                    file.size_bytes(),
                    file.sha256(),
                )
                .unwrap();
            owned.mark_ready(file, export.ready_at().unwrap()).unwrap();
        }
        owned
    }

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

        fn usecase(&self) -> PurgeUserExportsUseCase {
            PurgeUserExportsUseCase::new(self.repository.clone(), self.storage.clone())
        }

        async fn purge(
            &self,
            user_id: Uuid,
            entry: InboxEntry,
        ) -> Result<Vec<CompanyExport>, UseCaseError> {
            self.usecase()
                .handle(
                    &Caller::system(None),
                    PurgeUserExportsRequest {
                        user_id,
                        inbox: entry,
                    },
                )
                .await
                .map(|response| response.data)
        }
    }

    #[tokio::test]
    async fn expires_the_ready_exports_of_the_user_at_once_and_deletes_their_files() {
        let user_id = Uuid::now_v7();
        let ready = of(user_id, ready_at(Utc::now()));
        let setup = Setup::new(vec![ready.clone()]);

        let acted = setup.purge(user_id, inbox(SUBSCRIBER)).await.unwrap();

        assert_eq!(acted.len(), 1);
        let saved = setup.repository.find(ready.id()).unwrap();
        assert_eq!(saved.status(), ExportStatus::Expired);
        assert!(setup.storage.keys().is_empty());
        assert_eq!(setup.storage.deleted(), [ready.storage_key()]);
    }

    #[tokio::test]
    async fn marks_an_export_still_building_to_expire_as_soon_as_it_is_ready() {
        let user_id = Uuid::now_v7();
        let waiting = of(user_id, building());
        let setup = Setup::new(vec![waiting.clone()]);

        setup.purge(user_id, inbox(SUBSCRIBER)).await.unwrap();

        let saved = setup.repository.find(waiting.id()).unwrap();
        assert_eq!(saved.status(), ExportStatus::Building);
        assert!(saved.requester_purged_at().is_some());
        assert!(setup.storage.deleted().is_empty());
    }

    #[tokio::test]
    async fn leaves_the_exports_of_other_users_alone() {
        let user_id = Uuid::now_v7();
        let other = ready_at(Utc::now());
        let setup = Setup::new(vec![of(user_id, ready_at(Utc::now())), other.clone()]);

        setup.purge(user_id, inbox(SUBSCRIBER)).await.unwrap();

        let saved = setup.repository.find(other.id()).unwrap();
        assert_eq!(saved.status(), ExportStatus::Ready);
        assert_eq!(saved.requester_purged_at(), None);
        assert_eq!(setup.storage.keys(), [other.storage_key()]);
    }

    #[tokio::test]
    async fn records_one_action_with_only_the_counts_and_the_inbox_entry() {
        let user_id = Uuid::now_v7();
        let setup = Setup::new(vec![
            of(user_id, ready_at(Utc::now())),
            of(user_id, building()),
            of(user_id, building()),
        ]);
        let entry = inbox(SUBSCRIBER);

        setup.purge(user_id, entry).await.unwrap();

        let actions = setup.repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "data_export.user_purged");
        assert_eq!(actions[0].entity, "user");
        assert_eq!(actions[0].entity_id, user_id);
        assert_eq!(actions[0].before, None);
        assert_eq!(
            actions[0].after,
            Some(json!({ "expired": 1, "building": 2, "kept": 0 }))
        );
        assert_eq!(actions[0].subject_ids, [user_id]);
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn a_user_without_exports_records_only_the_inbox_entry() {
        let setup = Setup::new(Vec::new());
        let entry = inbox(SUBSCRIBER);

        let acted = setup.purge(Uuid::now_v7(), entry).await.unwrap();

        assert!(acted.is_empty());
        assert!(setup.repository.actions().is_empty());
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn an_expired_export_is_left_as_it_is() {
        let user_id = Uuid::now_v7();
        let mut expired = of(user_id, ready_at(Utc::now() - TimeDelta::days(40)));
        expired.expire().unwrap();
        let setup = Setup::new(vec![expired.clone()]);

        let acted = setup.purge(user_id, inbox(SUBSCRIBER)).await.unwrap();

        assert!(acted.is_empty());
        assert_eq!(setup.repository.find(expired.id()), Some(expired));
    }

    #[tokio::test]
    async fn a_storage_failure_changes_nothing_so_the_event_is_delivered_again() {
        let user_id = Uuid::now_v7();
        let ready = of(user_id, ready_at(Utc::now()));
        let setup = Setup::new(vec![ready.clone()]);
        setup.storage.fail_deletes(true);
        let entry = inbox(SUBSCRIBER);

        let result = setup.purge(user_id, entry).await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert_eq!(
            setup.repository.find(ready.id()).unwrap().status(),
            ExportStatus::Ready
        );
        assert!(!setup.repository.inbox_has(&entry));
        assert!(setup.repository.actions().is_empty());
    }

    #[tokio::test]
    async fn the_same_event_delivered_again_records_nothing_else() {
        let user_id = Uuid::now_v7();
        let setup = Setup::new(vec![of(user_id, building())]);
        let entry = inbox(SUBSCRIBER);
        setup.purge(user_id, entry).await.unwrap();

        let acted = setup
            .purge(
                user_id,
                InboxEntry {
                    event_id: entry.event_id,
                    subscriber: SUBSCRIBER,
                },
            )
            .await
            .unwrap();

        assert!(acted.is_empty());
        assert_eq!(setup.repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_storage_failure_on_the_second_file_changes_nothing_and_the_retry_finishes_it() {
        let user_id = Uuid::now_v7();
        let (first, second) = (
            of(user_id, ready_at(Utc::now())),
            of(user_id, ready_at(Utc::now())),
        );
        let setup = Setup::new(vec![first.clone(), second.clone()]);
        setup.storage.fail_deletes_of(&second.storage_key(), true);
        let entry = inbox(SUBSCRIBER);

        let failed = setup.purge(user_id, entry).await;

        assert!(matches!(failed, Err(UseCaseError::Gateway { .. })));
        for export in [&first, &second] {
            assert_eq!(
                setup.repository.find(export.id()).unwrap().status(),
                ExportStatus::Ready
            );
        }
        assert!(!setup.repository.inbox_has(&entry));
        assert!(setup.repository.actions().is_empty());

        setup.storage.fail_deletes_of(&second.storage_key(), false);
        let retried = setup.purge(user_id, entry).await.unwrap();

        assert_eq!(retried.len(), 2);
        for export in [&first, &second] {
            assert_eq!(
                setup.repository.find(export.id()).unwrap().status(),
                ExportStatus::Expired
            );
        }
        assert!(setup.storage.keys().is_empty());
        assert_eq!(setup.repository.actions().len(), 1);
        assert!(setup.repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn purging_one_owner_keeps_the_file_for_the_others_until_the_last_one() {
        let owners = [Uuid::now_v7(), Uuid::now_v7()];
        for (first, last) in [(owners[0], owners[1]), (owners[1], owners[0])] {
            let export = ready_with_owners(&owners, Utc::now());
            let setup = Setup::new(vec![export.clone()]);

            setup.purge(first, inbox(SUBSCRIBER)).await.unwrap();

            let saved = setup.repository.find(export.id()).unwrap();
            assert_eq!(saved.status(), ExportStatus::Ready);
            assert!(!saved.is_downloadable_by(first, Utc::now()));
            assert!(saved.is_downloadable_by(last, Utc::now()));
            assert_eq!(setup.storage.keys(), [export.storage_key()]);
            assert_eq!(
                setup.repository.actions()[0].after,
                Some(json!({ "expired": 0, "building": 0, "kept": 1 }))
            );

            setup.purge(last, inbox(SUBSCRIBER)).await.unwrap();

            let saved = setup.repository.find(export.id()).unwrap();
            assert_eq!(saved.status(), ExportStatus::Expired);
            assert!(setup.storage.keys().is_empty());
        }
    }

    #[tokio::test]
    async fn purging_another_owner_while_it_is_built_ends_only_his_access() {
        let (requester, owner) = (Uuid::now_v7(), Uuid::now_v7());
        let export = building_with_owners(&[requester, owner]);
        let setup = Setup::new(vec![export.clone()]);

        setup.purge(owner, inbox(SUBSCRIBER)).await.unwrap();

        let saved = setup.repository.find(export.id()).unwrap();
        assert_eq!(saved.status(), ExportStatus::Building);
        assert_eq!(saved.requester_purged_at(), None);
        assert!(saved.other_downloader_ids().is_empty());
        assert_eq!(saved.owner_ids(), [requester, owner]);
    }

    #[tokio::test]
    async fn only_the_system_purges_a_user_exports() {
        let user_id = Uuid::now_v7();
        let ready = of(user_id, ready_at(Utc::now()));
        let setup = Setup::new(vec![ready.clone()]);

        for caller in not_system() {
            let result = setup
                .usecase()
                .handle(
                    &caller,
                    PurgeUserExportsRequest {
                        user_id,
                        inbox: inbox(SUBSCRIBER),
                    },
                )
                .await;

            assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        }
        assert_eq!(setup.storage.keys(), [ready.storage_key()]);
    }
}
