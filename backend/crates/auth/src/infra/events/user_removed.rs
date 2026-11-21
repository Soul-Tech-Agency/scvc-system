use std::error::Error;

use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserRemoved};

use super::decode;
use crate::application::usecases::session::end_user_sessions::{
    EndUserSessionsRequest, EndUserSessionsUseCase,
};

pub(crate) struct UserRemovedSubscriber {
    usecase: EndUserSessionsUseCase,
}

impl UserRemovedSubscriber {
    pub(crate) fn new(usecase: EndUserSessionsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserRemovedSubscriber {
    fn name(&self) -> &'static str {
        "auth.UserRemoved"
    }

    fn event_type(&self) -> &'static str {
        UserRemoved::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<UserRemoved>(event)?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                EndUserSessionsRequest {
                    user_id: payload.user_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(count = response.data, "sessions ended for removed user");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;

    fn subscriber() -> UserRemovedSubscriber {
        UserRemovedSubscriber::new(EndUserSessionsUseCase::new(Arc::new(crate::application::repositories::fakes::session_repository::FakeSessionRepository::new(Arc::new(crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository::default())))))
    }

    #[test]
    fn subscribes_to_userremoved_with_a_stable_name() {
        let subscriber = subscriber();

        assert_eq!(subscriber.name(), "auth.UserRemoved");
        assert_eq!(subscriber.event_type(), "UserRemoved");
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload_without_echoing_it() {
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserRemoved {
                user_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "user": "ana@example.com" });

        let error = subscriber().handle(&event).await.unwrap_err();

        assert_eq!(error.to_string(), "invalid UserRemoved payload");
    }
}
