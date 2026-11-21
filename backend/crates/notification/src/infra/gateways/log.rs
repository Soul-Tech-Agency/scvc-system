use async_trait::async_trait;
use shared_kernel::UseCaseError;

use crate::application::gateways::message_gateway::{Message, MessageGateway};

#[derive(Default)]
pub struct LogGateway {}

impl LogGateway {
    pub fn new() -> Self {
        Self {}
    }
}

#[async_trait]
impl MessageGateway for LogGateway {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        tracing::info!(
            channel = message.channel.as_str(),
            destination = %message.destination,
            subject = message.subject.as_deref(),
            body = %message.body,
            "message not sent: development log gateway"
        );
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::enterprise::value_objects::Template;

    #[tokio::test]
    async fn returns_no_provider_id() {
        let message = Message {
            channel: Channel::Email,
            destination: "ana@example.com".into(),
            template: Template::LoginCode,
            subject: Some("Seu código de acesso: 123456".into()),
            body: "Use o código 123456".into(),
        };

        assert_eq!(LogGateway::new().send(&message).await.unwrap(), None);
    }
}
