use async_trait::async_trait;
use shared_kernel::UseCaseError;

use crate::application::gateways::message_gateway::{Message, MessageGateway};

#[derive(Debug, Default, Clone, Copy)]
pub struct LogGateway;

#[async_trait]
impl MessageGateway for LogGateway {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        tracing::info!(
            channel = %message.channel,
            template = %message.template,
            destination = %message.destination,
            subject = message.subject.as_deref().unwrap_or_default(),
            body = %message.body,
            "development message, not sent"
        );
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Channel;

    use super::*;
    use crate::enterprise::value_objects::delivery::template::Template;

    #[tokio::test]
    async fn logs_instead_of_sending_and_has_no_provider_id() {
        let message = Message {
            channel: Channel::WhatsApp,
            destination: "+5514999999999".to_string(),
            template: Template::SignUpCode,
            subject: None,
            body: "123456 é o seu código".to_string(),
        };

        assert_eq!(LogGateway.send(&message).await.unwrap(), None);
    }
}
