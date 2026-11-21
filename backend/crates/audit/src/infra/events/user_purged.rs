use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurged};

use crate::application::usecases::records::anonymize::{
    AnonymizeRecordsRequest, AnonymizeRecordsUseCase,
};
use crate::enterprise::value_objects::SubjectKind;

pub(crate) struct UserPurgedSubscriber {
    usecase: AnonymizeRecordsUseCase,
}

impl UserPurgedSubscriber {
    pub(crate) fn new(usecase: AnonymizeRecordsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserPurgedSubscriber {
    fn name(&self) -> &'static str {
        "audit.UserPurged"
    }

    fn event_type(&self) -> &'static str {
        UserPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload = event
            .decode::<UserPurged>()
            .map_err(|_| "invalid UserPurged payload")?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                AnonymizeRecordsRequest {
                    kind: SubjectKind::User,
                    subject_id: payload.user_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            processed = response.data.is_some(),
            request_records = response.request_records,
            change_records = response.change_records,
            "UserPurged handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::enterprise::entities::request_record::tests::record_by;

    fn subscriber(fake: &std::sync::Arc<FakeAudit>) -> UserPurgedSubscriber {
        UserPurgedSubscriber::new(AnonymizeRecordsUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
        ))
    }

    #[tokio::test]
    async fn anonymizes_the_users_records_once_per_event() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        fake.state().requests.push(record_by(user_id));
        let event = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id });
        let subscriber = subscriber(&fake);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let state = fake.state();
        assert_ne!(state.requests[0].actor_id(), Some(user_id));
        assert_eq!(state.actions.len(), 1);
        assert!(state.inbox.contains(&(event.id, "audit.UserPurged")));
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let fake = FakeAudit::new();
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );
        event.payload = json!({ "user": "x" });

        assert!(subscriber(&fake).handle(&event).await.is_err());
    }

    #[test]
    fn subscribes_to_user_purged_with_a_stable_name() {
        let subscriber = subscriber(&FakeAudit::new());

        assert_eq!(subscriber.name(), "audit.UserPurged");
        assert_eq!(subscriber.event_type(), "UserPurged");
    }
}
