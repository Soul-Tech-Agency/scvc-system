use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurged};

use crate::application::usecases::purge_user_credentials::{
    PurgeUserCredentialsRequest, PurgeUserCredentialsUseCase,
};

pub struct UserPurgedSubscriber {
    usecase: PurgeUserCredentialsUseCase,
}

impl UserPurgedSubscriber {
    pub fn new(usecase: PurgeUserCredentialsUseCase) -> Self {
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
                PurgeUserCredentialsRequest {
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
            sessions = response.data.sessions,
            login_codes = response.data.login_codes,
            "UserPurged handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::credential_repository::FakeCredentialRepository;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::enterprise::entities::session::Session;
    use crate::enterprise::value_objects::secret::SecretHash;

    #[tokio::test]
    async fn deletes_the_credentials_of_the_purged_user() {
        let user_id = Uuid::now_v7();
        let sessions = Arc::new(FakeSessionRepository::with(vec![
            Session::new(user_id, SecretHash::of("token"), None, None).unwrap(),
        ]));
        let credentials = Arc::new(FakeCredentialRepository::new(
            sessions.clone(),
            Arc::new(FakeLoginCodeRepository::default()),
        ));
        let subscriber =
            UserPurgedSubscriber::new(PurgeUserCredentialsUseCase::new(credentials.clone()));
        let event = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id });

        subscriber.handle(&event).await.unwrap();

        assert!(sessions.all().is_empty());
        assert!(credentials.inbox_contains(&InboxEntry {
            event_id: event.id,
            subscriber: "auth.UserPurged",
        }));
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let credentials = Arc::new(FakeCredentialRepository::new(
            Arc::new(FakeSessionRepository::default()),
            Arc::new(FakeLoginCodeRepository::default()),
        ));
        let subscriber =
            UserPurgedSubscriber::new(PurgeUserCredentialsUseCase::new(credentials.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );
        event.payload["user_id"] = serde_json::json!(52998224725_i64);

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert!(!error.contains("52998224725"), "{error}");
        assert!(!credentials.inbox_contains(&InboxEntry {
            event_id: event.id,
            subscriber: "auth.UserPurged",
        }));
    }
}
