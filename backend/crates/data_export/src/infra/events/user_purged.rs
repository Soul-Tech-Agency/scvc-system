use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurged};
use tracing::Instrument;

use super::span;
use crate::application::usecases::company_export::purge_user::{
    PurgeUserExportsRequest, PurgeUserExportsUseCase,
};

pub struct UserPurgedSubscriber {
    usecase: PurgeUserExportsUseCase,
}

impl UserPurgedSubscriber {
    pub fn new(usecase: PurgeUserExportsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserPurgedSubscriber {
    fn name(&self) -> &'static str {
        "data_export.UserPurged"
    }

    fn event_type(&self) -> &'static str {
        UserPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: UserPurged = event
            .decode()
            .map_err(|_| "could not decode the UserPurged payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                PurgeUserExportsRequest {
                    user_id: payload.user_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .instrument(span(self.name(), event))
            .await?;

        tracing::debug!(
            event_id = %event.id,
            exports = response.data.len(),
            "UserPurged handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::file_storage::FakeFileStorage;
    use crate::application::repositories::fakes::company_export_repository::FakeCompanyExportRepository;
    use crate::enterprise::entities::company_export::tests::file_of;
    use crate::enterprise::entities::company_export::{CompanyExport, NewCompanyExport};
    use crate::enterprise::value_objects::company_export::export_status::ExportStatus;

    #[tokio::test]
    async fn expires_the_ready_exports_of_the_purged_user() {
        let user_id = Uuid::now_v7();
        let mut export = CompanyExport::new(NewCompanyExport {
            company_id: Uuid::now_v7(),
            purge_request_id: Uuid::now_v7(),
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by: user_id,
            owner_ids: vec![user_id],
        })
        .unwrap();
        let file = file_of(&export);
        export.mark_ready(file, Utc::now()).unwrap();
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![export.clone()]));
        let storage = Arc::new(FakeFileStorage::with(&export.storage_key(), b"zip"));
        let subscriber = UserPurgedSubscriber::new(PurgeUserExportsUseCase::new(
            repository.clone(),
            storage.clone(),
        ));
        let event = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id });

        subscriber.handle(&event).await.unwrap();

        assert_eq!(
            repository.find(export.id()).unwrap().status(),
            ExportStatus::Expired
        );
        assert!(storage.keys().is_empty());
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "data_export.UserPurged",
        }));
    }

    #[tokio::test]
    async fn a_storage_failure_asks_for_the_event_to_be_delivered_again_without_leaking_the_url() {
        let user_id = Uuid::now_v7();
        let mut export = CompanyExport::new(NewCompanyExport {
            company_id: Uuid::now_v7(),
            purge_request_id: Uuid::now_v7(),
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by: user_id,
            owner_ids: vec![user_id],
        })
        .unwrap();
        let file = file_of(&export);
        export.mark_ready(file, Utc::now()).unwrap();
        let repository = Arc::new(FakeCompanyExportRepository::with(vec![export.clone()]));
        let storage = Arc::new(FakeFileStorage::with(&export.storage_key(), b"zip"));
        storage.fail_deletes(true);
        let subscriber = UserPurgedSubscriber::new(PurgeUserExportsUseCase::new(
            repository.clone(),
            storage.clone(),
        ));
        let event = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id });

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert_eq!(error, "fake_storage failed");
        assert_eq!(
            repository.find(export.id()).unwrap().status(),
            ExportStatus::Ready
        );
        assert!(!repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "data_export.UserPurged",
        }));
        assert_eq!(storage.keys(), [export.storage_key()]);
    }
}
