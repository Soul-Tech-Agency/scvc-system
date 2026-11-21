use std::error::Error;

use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurged};

use super::decode;
use crate::application::usecases::session::purge_user_data::{
    PurgeUserDataRequest, PurgeUserDataUseCase,
};

pub(crate) struct UserPurgedSubscriber {
    usecase: PurgeUserDataUseCase,
}

impl UserPurgedSubscriber {
    pub(crate) fn new(usecase: PurgeUserDataUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserPurgedSubscriber {
    fn name(&self) -> &'static str {
        "auth.UserPurged"
    }

    fn event_type(&self) -> &'static str {
        UserPurged::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<UserPurged>(event)?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                PurgeUserDataRequest {
                    user_id: payload.user_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            login_codes = response.data.codes,
            sessions = response.data.sessions,
            "user data purged"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use uuid::Uuid;

    use super::*;

    fn subscriber() -> UserPurgedSubscriber {
        UserPurgedSubscriber::new(PurgeUserDataUseCase::new(Arc::new(crate::application::repositories::fakes::session_repository::FakeSessionRepository::new(Arc::new(crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository::default())))))
    }

    #[test]
    fn subscribes_to_userpurged_with_a_stable_name() {
        let subscriber = subscriber();

        assert_eq!(subscriber.name(), "auth.UserPurged");
        assert_eq!(subscriber.event_type(), "UserPurged");
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload_without_echoing_it() {
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "user": "ana@example.com" });

        let error = subscriber().handle(&event).await.unwrap_err();

        assert_eq!(error.to_string(), "invalid UserPurged payload");
    }
}
