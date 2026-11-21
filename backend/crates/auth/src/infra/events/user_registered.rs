use std::error::Error;

use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserRegistered};

use super::decode;
use crate::application::usecases::login_code::send_sign_up_code::{
    SendSignUpCodeRequest, SendSignUpCodeUseCase,
};

pub(crate) struct UserRegisteredSubscriber {
    usecase: SendSignUpCodeUseCase,
}

impl UserRegisteredSubscriber {
    pub(crate) fn new(usecase: SendSignUpCodeUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserRegisteredSubscriber {
    fn name(&self) -> &'static str {
        "auth.UserRegistered"
    }

    fn event_type(&self) -> &'static str {
        UserRegistered::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<UserRegistered>(event)?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                SendSignUpCodeRequest {
                    user_id: payload.user_id,
                    channel: payload.confirmation_channel,
                    email: payload.email,
                    phone: payload.phone,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(sent = response.sent, "sign-up code handled");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Utc;
    use shared_kernel::events::LoginCodeRequested;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::application::config::AuthConfig;
    use crate::application::repositories::traits::login_code_repository::LoginCodeRepository;
    use crate::infra::database::login_code_repository::PgLoginCodeRepository;
    use crate::infra::database::test_support::{create_outbox, outbox_types};

    #[sqlx::test(migrator = "crate::infra::database::MIGRATOR")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn sends_a_sign_up_code_once(pool: PgPool) {
        create_outbox(&pool).await;
        let codes = Arc::new(PgLoginCodeRepository::new(pool.clone()));
        let subscriber = UserRegisteredSubscriber::new(SendSignUpCodeUseCase::new(
            codes.clone(),
            AuthConfig::new(vec![7; 32], false).unwrap(),
        ));
        let user_id = Uuid::now_v7();
        let event = EventEnvelope::new(
            &Caller::system(None),
            &UserRegistered {
                user_id,
                email: "ana@example.com".into(),
                phone: "+5514999999999".into(),
                confirmation_channel: Channel::WhatsApp,
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let code = codes
            .find_latest(user_id, LoginCodePurpose::SignUp)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(code.destination(), "+5514999999999");
        assert!(code.expires_at() > Utc::now());
        assert_eq!(
            outbox_types(&pool).await,
            vec!["ActionPerformed", LoginCodeRequested::TYPE]
        );
        let sensitive: bool = sqlx::query_scalar(
            "SELECT sensitive FROM outbox.events WHERE event_type = 'LoginCodeRequested'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(sensitive);
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload_without_echoing_it() {
        let pool = PgPool::connect_lazy("postgres://localhost/unused").unwrap();
        let subscriber = UserRegisteredSubscriber::new(SendSignUpCodeUseCase::new(
            Arc::new(PgLoginCodeRepository::new(pool)),
            AuthConfig::new(vec![7; 32], false).unwrap(),
        ));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserRegistered {
                user_id: Uuid::now_v7(),
                email: "ana@example.com".into(),
                phone: "+5514999999999".into(),
                confirmation_channel: Channel::Email,
            },
        );
        event.payload = serde_json::json!({ "email": "secret@example.com" });

        let error = subscriber.handle(&event).await.unwrap_err();

        assert_eq!(error.to_string(), "invalid UserRegistered payload");
    }
}
