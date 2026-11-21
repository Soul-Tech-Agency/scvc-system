use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserConfirmed};

use crate::application::usecases::user::confirm::{ConfirmUserRequest, ConfirmUserUseCase};

pub(crate) struct UserConfirmedSubscriber {
    usecase: ConfirmUserUseCase,
}

impl UserConfirmedSubscriber {
    pub(crate) fn new(usecase: ConfirmUserUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserConfirmedSubscriber {
    fn name(&self) -> &'static str {
        "party.UserConfirmed"
    }

    fn event_type(&self) -> &'static str {
        UserConfirmed::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload = event
            .decode::<UserConfirmed>()
            .map_err(|_| "invalid UserConfirmed payload")?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                ConfirmUserRequest {
                    user_id: payload.user_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            confirmed = response.data.is_some(),
            "UserConfirmed handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Utc;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::enterprise::entities::user::tests::user;

    #[tokio::test]
    async fn confirms_the_user_once_per_event() {
        let fake = FakeParty::new();
        let user = user();
        fake.add_user(user.clone());
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(fake.clone()));
        let event = EventEnvelope::new(
            &Caller::new(None, CallerKind::User(user.id())),
            &UserConfirmed { user_id: user.id() },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert!(fake.user(user.id()).unwrap().confirmed_at().unwrap() <= Utc::now());
        assert_eq!(fake.actions().len(), 1);
        assert_eq!(fake.state().inbox[0].subscriber, "party.UserConfirmed");
        let _: Arc<dyn EventSubscriber> = Arc::new(subscriber);
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(FakeParty::new()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: uuid::Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "user": "x" });

        assert!(subscriber.handle(&event).await.is_err());
    }

    #[test]
    fn subscribes_to_user_confirmed_with_a_stable_name() {
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(FakeParty::new()));

        assert_eq!(subscriber.name(), "party.UserConfirmed");
        assert_eq!(subscriber.event_type(), "UserConfirmed");
    }
}
