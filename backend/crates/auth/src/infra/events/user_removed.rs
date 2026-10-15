use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserRemoved};

use crate::application::usecases::session::end_of_user::{
    EndUserSessionsRequest, EndUserSessionsUseCase,
};

pub struct UserRemovedSubscriber {
    usecase: EndUserSessionsUseCase,
}

impl UserRemovedSubscriber {
    pub fn new(usecase: EndUserSessionsUseCase) -> Self {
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

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: UserRemoved = event
            .decode()
            .map_err(|_| "could not decode the UserRemoved payload")?;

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

        tracing::debug!(
            event_id = %event.id,
            sessions = response.data.len(),
            "UserRemoved handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::enterprise::entities::session::Session;
    use crate::enterprise::value_objects::secret::SecretHash;

    #[tokio::test]
    async fn ends_the_sessions_of_the_removed_user() {
        let user_id = Uuid::now_v7();
        let session = Session::new(user_id, SecretHash::of("token"), None, None).unwrap();
        let repository = Arc::new(FakeSessionRepository::with(vec![session.clone()]));
        let subscriber =
            UserRemovedSubscriber::new(EndUserSessionsUseCase::new(repository.clone()));
        let event = EventEnvelope::new(&Caller::system(None), &UserRemoved { user_id });

        subscriber.handle(&event).await.unwrap();

        assert!(
            repository
                .stored(session.id())
                .unwrap()
                .ended_at()
                .is_some()
        );
        assert!(repository.inbox_contains(&InboxEntry {
            event_id: event.id,
            subscriber: "auth.UserRemoved",
        }));
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeSessionRepository::default());
        let subscriber =
            UserRemovedSubscriber::new(EndUserSessionsUseCase::new(repository.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserRemoved {
                user_id: Uuid::now_v7(),
            },
        );
        event.payload["user_id"] = serde_json::json!(52998224725_i64);

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert!(!error.contains("52998224725"), "{error}");
        assert!(repository.actions().is_empty());
    }
}
