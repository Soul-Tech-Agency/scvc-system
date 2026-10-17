use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{ActionPerformed, Event, EventEnvelope, EventSubscriber, InboxEntry};

use crate::application::usecases::change_record::register::{
    RegisterChangeRecordRequest, RegisterChangeRecordUseCase,
};

pub struct ActionPerformedSubscriber {
    usecase: RegisterChangeRecordUseCase,
}

impl ActionPerformedSubscriber {
    pub fn new(usecase: RegisterChangeRecordUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for ActionPerformedSubscriber {
    fn name(&self) -> &'static str {
        "audit.ActionPerformed"
    }

    fn event_type(&self) -> &'static str {
        ActionPerformed::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let performed: ActionPerformed = event
            .decode()
            .map_err(|_| "could not decode the ActionPerformed payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                RegisterChangeRecordRequest {
                    event_id: event.id,
                    occurred_at: event.occurred_at,
                    performed,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            registered = response.data.is_some(),
            "ActionPerformed handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;
    use shared_kernel::CallerKind;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::change_record_repository::FakeChangeRecordRepository;

    #[tokio::test]
    async fn registers_the_change_once_under_the_event_id() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let subscriber =
            ActionPerformedSubscriber::new(RegisterChangeRecordUseCase::new(repository.clone()));
        let action = ActionPerformed::new(
            &Caller::new(Some(Uuid::now_v7()), CallerKind::User(Uuid::now_v7())),
            "party.user.update",
            "user",
            Uuid::now_v7(),
        )
        .after(json!({ "name": "Ana" }))
        .personal_fields(["/name"]);
        let event = action.envelope();

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let records = repository.all();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id(), event.id);
        assert_eq!(records[0].action(), "party.user.update");
        assert_eq!(records[0].request_id(), action.request_id);
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "audit.ActionPerformed",
        }));
    }

    #[tokio::test]
    async fn registers_the_permission_the_event_carries_and_none_for_an_older_event() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let subscriber =
            ActionPerformedSubscriber::new(RegisterChangeRecordUseCase::new(repository.clone()));
        let protected = ActionPerformed::new(
            &Caller::system(None),
            "party.partner_payment_account.register",
            "partner_payment_account",
            Uuid::now_v7(),
        )
        .after(json!({ "pix_key": "52998224725" }))
        .personal_fields(["/pix_key"])
        .read_permission("partner_payment_account:read")
        .envelope();
        let older = ActionPerformed::new(
            &Caller::system(None),
            "party.partner.update",
            "partner",
            Uuid::now_v7(),
        )
        .envelope();
        assert!(older.payload.get("read_permission").is_none());

        subscriber.handle(&protected).await.unwrap();
        subscriber.handle(&older).await.unwrap();

        let records = repository.all();
        assert_eq!(
            records[0].read_permission(),
            Some("partner_payment_account:read")
        );
        assert_eq!(records[1].read_permission(), None);
    }

    #[tokio::test]
    async fn a_payload_of_another_shape_is_an_error_and_registers_nothing() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let subscriber =
            ActionPerformedSubscriber::new(RegisterChangeRecordUseCase::new(repository.clone()));
        let mut event = ActionPerformed::new(
            &Caller::system(None),
            "party.user.update",
            "user",
            Uuid::now_v7(),
        )
        .envelope();
        event.payload = json!({ "user_id": Uuid::now_v7() });

        assert!(subscriber.handle(&event).await.is_err());
        assert!(repository.all().is_empty());
        assert!(!repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "audit.ActionPerformed",
        }));
    }

    #[tokio::test]
    async fn an_anonymization_of_the_system_registers_like_any_other_change() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let subscriber =
            ActionPerformedSubscriber::new(RegisterChangeRecordUseCase::new(repository.clone()));
        let event = ActionPerformed::new(
            &Caller::system(None),
            "audit.records.anonymize",
            "user",
            Uuid::now_v7(),
        )
        .after(json!({ "request_records": 2, "change_records": 1 }))
        .envelope();

        subscriber.handle(&event).await.unwrap();

        let records = repository.all();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].action(), "audit.records.anonymize");
        assert_eq!(
            records[0].after(),
            Some(&json!({ "request_records": 2, "change_records": 1 }))
        );
        assert!(records[0].personal_fields().is_empty());
        assert!(records[0].subject_ids().is_empty());
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeChangeRecordRepository::default());
        let subscriber =
            ActionPerformedSubscriber::new(RegisterChangeRecordUseCase::new(repository.clone()));
        let mut event = ActionPerformed::new(
            &Caller::system(None),
            "party.user.update",
            "user",
            Uuid::now_v7(),
        )
        .after(json!({ "name": "Ana Souza" }))
        .personal_fields(["/name"])
        .envelope();
        event.payload["personal_fields"] = json!("Ana Souza");

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert!(!error.contains("Ana Souza"), "{error}");
        assert!(repository.all().is_empty());
    }
}
