mod archive;
pub mod build;
pub mod download;
pub mod expire;
pub mod list;
pub mod purge_user;
pub mod register;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, CallerKind, Origin, UseCaseError};

use crate::application::gateways::file_storage::FileStorage;
use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::enterprise::entities::company_export::CompanyExport;

const ENTITY: &str = "company_export";

fn require_system(origin: &impl Origin) -> Result<(), UseCaseError> {
    match origin.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

fn file_state(export: &CompanyExport) -> Value {
    json!({
        "status": export.status().as_str(),
        "attempts": export.attempts(),
        "last_error": export.last_error(),
        "next_attempt_at": export.next_attempt_at(),
        "size_bytes": export.file().map(|file| file.size_bytes()),
        "sha256": export.file().map(|file| file.sha256()),
        "ready_at": export.ready_at(),
        "expires_at": export.expires_at(),
    })
}

async fn expire_file(
    actor: &Actor,
    company_export_repository: &dyn CompanyExportRepository,
    file_storage: &dyn FileStorage,
    export: &mut CompanyExport,
) -> Result<(), UseCaseError> {
    let mut expired = export.clone();
    expired.expire()?;
    if let Some(file) = export.file() {
        file_storage.delete(file.key()).await?;
    }

    let action = ActionPerformed::new(
        actor,
        "data_export.company_export.expire",
        ENTITY,
        export.id(),
    )
    .before(file_state(export))
    .after(file_state(&expired))
    .subject_ids([export.requested_by()]);
    company_export_repository
        .save_expired(&expired, &action)
        .await?;

    *export = expired;
    Ok(())
}

#[cfg(test)]
pub(crate) mod fixtures {
    use shared_kernel::events::InboxEntry;
    use shared_kernel::{Caller, CallerKind};
    use uuid::Uuid;

    pub fn inbox(subscriber: &'static str) -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber,
        }
    }

    pub fn user(user_id: Uuid) -> Caller {
        Caller::new(None, CallerKind::User(user_id))
    }

    pub fn not_system() -> [Caller; 3] {
        [
            Caller::new(None, CallerKind::Anonymous),
            Caller::new(None, CallerKind::User(Uuid::now_v7())),
            Caller::new(None, CallerKind::Integration(Uuid::now_v7())),
        ]
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{TimeDelta, Utc};
    use shared_kernel::Caller;

    use super::*;
    use crate::application::gateways::fakes::file_storage::FakeFileStorage;
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::enterprise::entities::company_export::tests::ready_at;
    use crate::enterprise::value_objects::company_export::export_status::ExportStatus;

    #[test]
    fn only_the_system_passes() {
        assert!(require_system(&Caller::system(None)).is_ok());
        for caller in fixtures::not_system() {
            assert!(matches!(
                require_system(&caller),
                Err(UseCaseError::Forbidden("system"))
            ));
        }
    }

    #[test]
    fn the_file_state_has_the_status_size_and_sha256_but_never_the_key_or_name() {
        let export = ready_at(Utc::now());

        let state = file_state(&export);

        assert_eq!(state["status"], "ready");
        assert_eq!(state["size_bytes"], 2048);
        assert_eq!(state["sha256"].as_str().map(str::len), Some(64));
        let text = state.to_string();
        assert!(!text.contains("company-exports/"));
        assert!(!text.contains(".zip"));
    }

    #[tokio::test]
    async fn expiring_deletes_the_file_and_saves_the_export_expired() {
        let mut export = ready_at(Utc::now() - TimeDelta::days(31));
        let key = export.storage_key();
        let repository = FakeCompanyExportRepository::with(vec![export.clone()]);
        let storage = FakeFileStorage::with(&key, b"zip");
        let actor = Actor::system(None, export.company_id());

        expire_file(&actor, &repository, &storage, &mut export)
            .await
            .unwrap();

        assert_eq!(export.status(), ExportStatus::Expired);
        assert_eq!(storage.object(&key), None);
        assert_eq!(repository.find(export.id()), Some(export.clone()));
        let action = &repository.actions()[0];
        assert_eq!(action.action, "data_export.company_export.expire");
        assert_eq!(action.entity, "company_export");
        assert_eq!(action.company_id, Some(export.company_id()));
        assert_eq!(action.before.as_ref().unwrap()["status"], "ready");
        assert_eq!(action.after.as_ref().unwrap()["status"], "expired");
    }

    #[tokio::test]
    async fn a_failed_delete_keeps_the_export_ready() {
        let mut export = ready_at(Utc::now() - TimeDelta::days(31));
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![export.clone()]));
        let storage = FakeFileStorage::with(&export.storage_key(), b"zip");
        storage.fail_deletes(true);
        let actor = Actor::system(None, export.company_id());

        let result = expire_file(&actor, repository.as_ref(), &storage, &mut export).await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert_eq!(export.status(), ExportStatus::Ready);
        assert_eq!(
            repository.find(export.id()).unwrap().status(),
            ExportStatus::Ready
        );
        assert!(repository.actions().is_empty());
    }
}
