use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserRegistered};
use shared_kernel::value_objects::Channel;

use crate::application::usecases::login_code::send_sign_up_code::{
    SendSignUpCodeRequest, SendSignUpCodeUseCase,
};
use crate::infra::{Settings, log_code};

pub struct UserRegisteredSubscriber {
    usecase: SendSignUpCodeUseCase,
    settings: Settings,
}

impl UserRegisteredSubscriber {
    pub fn new(usecase: SendSignUpCodeUseCase, settings: Settings) -> Self {
        Self { usecase, settings }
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

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: UserRegistered = event
            .decode()
            .map_err(|_| "could not decode the UserRegistered payload")?;
        let destination = match payload.confirmation_channel {
            Channel::Email => payload
                .email
                .ok_or("the UserRegistered payload has no e-mail for the e-mail channel")?,
            Channel::WhatsApp => payload.phone,
        };

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                SendSignUpCodeRequest {
                    user_id: payload.user_id,
                    channel: payload.confirmation_channel,
                    destination,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        log_code(&self.settings, response.data.as_ref());

        tracing::debug!(
            event_id = %event.id,
            sent = response.data.is_some(),
            "UserRegistered handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::events::LoginCodeRequested;
    use shared_kernel::value_objects::LoginCodePurpose;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

    fn subscriber(repository: &Arc<FakeLoginCodeRepository>) -> UserRegisteredSubscriber {
        let secret = CodeSecret::new(&[7; 32]).unwrap();
        UserRegisteredSubscriber::new(
            SendSignUpCodeUseCase::new(repository.clone(), secret.clone()),
            Settings {
                code_secret: secret,
                log_codes: true,
            },
        )
    }

    fn registered(channel: Channel) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &UserRegistered {
                user_id: Uuid::now_v7(),
                email: Some("ana@example.com".to_string()),
                phone: "+5514999999999".to_string(),
                confirmation_channel: channel,
            },
        )
    }

    #[tokio::test]
    async fn sends_the_sign_up_code_to_the_email_when_the_user_chose_email() {
        let repository = Arc::new(FakeLoginCodeRepository::default());

        subscriber(&repository)
            .handle(&registered(Channel::Email))
            .await
            .unwrap();

        let event: LoginCodeRequested = repository.events()[0].decode().unwrap();
        assert_eq!(event.purpose, LoginCodePurpose::SignUp);
        assert_eq!(event.channel, Channel::Email);
        assert_eq!(event.destination, "ana@example.com");
    }

    #[tokio::test]
    async fn sends_the_sign_up_code_by_whatsapp_to_the_phone() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let envelope = registered(Channel::WhatsApp);

        subscriber(&repository).handle(&envelope).await.unwrap();

        let event: LoginCodeRequested = repository.events()[0].decode().unwrap();
        assert_eq!(event.channel, Channel::WhatsApp);
        assert_eq!(event.destination, "+5514999999999");
        assert!(repository.inbox_contains(&InboxEntry {
            event_id: envelope.id,
            subscriber: "auth.UserRegistered",
        }));
    }

    #[tokio::test]
    async fn an_email_confirmation_without_an_email_is_an_error_to_retry() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut envelope = registered(Channel::Email);
        envelope.payload["email"] = serde_json::Value::Null;

        assert!(subscriber(&repository).handle(&envelope).await.is_err());
        assert!(repository.all().is_empty());
    }

    #[tokio::test]
    async fn a_whatsapp_confirmation_without_an_email_sends_the_code_to_the_phone() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut envelope = registered(Channel::WhatsApp);
        envelope.payload["email"] = serde_json::Value::Null;

        subscriber(&repository).handle(&envelope).await.unwrap();

        let event: LoginCodeRequested = repository.events()[0].decode().unwrap();
        assert_eq!(event.channel, Channel::WhatsApp);
        assert_eq!(event.destination, "+5514999999999");
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_is_an_error_to_retry() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut envelope = registered(Channel::Email);
        envelope.payload = serde_json::json!({ "user_id": "nope" });

        assert!(subscriber(&repository).handle(&envelope).await.is_err());
        assert!(repository.all().is_empty());
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeLoginCodeRepository::default());
        let mut envelope = registered(Channel::Email);
        envelope.payload["phone"] = serde_json::json!(5514999999999_i64);

        let error = subscriber(&repository)
            .handle(&envelope)
            .await
            .unwrap_err()
            .to_string();

        assert!(!error.contains("5514999999999"), "{error}");
        assert!(!error.contains("ana@example.com"), "{error}");
        assert!(repository.all().is_empty());
    }
}
