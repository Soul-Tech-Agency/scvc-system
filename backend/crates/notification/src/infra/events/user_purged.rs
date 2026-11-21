use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurged};

use crate::application::usecases::delivery::purge_user::{
    PurgeUserDeliveriesRequest, PurgeUserDeliveriesUseCase,
};

pub(crate) struct UserPurgedSubscriber {
    usecase: PurgeUserDeliveriesUseCase,
}

impl UserPurgedSubscriber {
    pub(crate) fn new(usecase: PurgeUserDeliveriesUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserPurgedSubscriber {
    fn name(&self) -> &'static str {
        "notification.UserPurged"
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
                PurgeUserDeliveriesRequest {
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                    user_id: payload.user_id,
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            deleted = response.data,
            "UserPurged handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeDeliveries;
    use crate::enterprise::entities::Delivery;
    use crate::enterprise::entities::delivery::tests::fields;

    #[tokio::test]
    async fn deletes_the_users_deliveries_once_per_event() {
        let repository = FakeDeliveries::new();
        let user_id = Uuid::now_v7();
        repository.add(Delivery::new(fields(Uuid::now_v7(), user_id, Channel::Email)).unwrap());
        let subscriber =
            UserPurgedSubscriber::new(PurgeUserDeliveriesUseCase::new(repository.clone()));
        let event = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id });

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let state = repository.state();
        assert!(state.deliveries.is_empty());
        assert_eq!(state.actions.len(), 1);
        assert_eq!(state.inbox[0].subscriber, "notification.UserPurged");
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let subscriber =
            UserPurgedSubscriber::new(PurgeUserDeliveriesUseCase::new(FakeDeliveries::new()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "user": "x" });

        assert!(subscriber.handle(&event).await.is_err());
    }

    #[test]
    fn subscribes_with_a_stable_name() {
        let subscriber =
            UserPurgedSubscriber::new(PurgeUserDeliveriesUseCase::new(FakeDeliveries::new()));

        assert_eq!(subscriber.name(), "notification.UserPurged");
        assert_eq!(subscriber.event_type(), "UserPurged");
    }
}
