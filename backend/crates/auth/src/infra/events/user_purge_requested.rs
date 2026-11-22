use std::error::Error;

use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurgeRequested,
};

use super::decode;
use crate::application::usecases::login_code::send_user_purge_code::{
    SendUserPurgeCodeRequest, SendUserPurgeCodeUseCase,
};

pub(crate) struct UserPurgeRequestedSubscriber {
    usecase: SendUserPurgeCodeUseCase,
}

impl UserPurgeRequestedSubscriber {
    pub(crate) fn new(usecase: SendUserPurgeCodeUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserPurgeRequestedSubscriber {
    fn name(&self) -> &'static str {
        "auth.UserPurgeRequested"
    }

    fn event_type(&self) -> &'static str {
        UserPurgeRequested::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<UserPurgeRequested>(event)?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                SendUserPurgeCodeRequest {
                    purge_request_id: payload.purge_request_id,
                    user_id: payload.user_id,
                    channel: payload.channel,
                    destination: payload.destination,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(sent = response.sent, "user purge code handled");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::events::LoginCodeRequested;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::application::config::AuthConfig;
    use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
    use crate::infra::database::login_code_repository::PgLoginCodeRepository;
    use crate::infra::database::test_support::{create_outbox, outbox_types};

    fn event(user_id: Uuid, purge_request_id: Uuid) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &UserPurgeRequested {
                purge_request_id,
                user_id,
                channel: Channel::Email,
                destination: "ana@example.com".into(),
            },
        )
    }

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn sends_a_user_purge_code_once(pool: PgPool) {
        create_outbox(&pool).await;
        let codes = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let subscriber = UserPurgeRequestedSubscriber::new(SendUserPurgeCodeUseCase::new(
            codes.clone(),
            AuthConfig::new(vec![7; 32], false).unwrap(),
        ));
        let user_id = Uuid::now_v7();
        let purge_request_id = Uuid::now_v7();
        let event = event(user_id, purge_request_id);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let code = codes
            .find_latest(user_id, LoginCodePurpose::UserPurge)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(code.purge_request_id(), Some(purge_request_id));
        assert_eq!(code.destination(), "ana@example.com");
        assert_eq!(
            outbox_types(&pool).await,
            vec!["ActionPerformed", LoginCodeRequested::TYPE]
        );
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload_without_echoing_it() {
        let pool = PgPool::connect_lazy("postgres://localhost/unused").unwrap();
        let subscriber = UserPurgeRequestedSubscriber::new(SendUserPurgeCodeUseCase::new(
            Arc::new(PgLoginCodeRepository::new(pool)),
            AuthConfig::new(vec![7; 32], false).unwrap(),
        ));
        let mut event = event(Uuid::now_v7(), Uuid::now_v7());
        event.payload = serde_json::json!({ "destination": "secret@example.com" });

        let error = subscriber.handle(&event).await.unwrap_err();

        assert_eq!(error.to_string(), "invalid UserPurgeRequested payload");
    }
}
