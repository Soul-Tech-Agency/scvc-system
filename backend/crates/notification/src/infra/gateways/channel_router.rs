use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Channel;

use crate::application::gateways::message_gateway::{Message, MessageGateway};

pub struct ChannelRouter {
    email: Arc<dyn MessageGateway>,
    whatsapp: Arc<dyn MessageGateway>,
}

impl ChannelRouter {
    pub fn new(email: Arc<dyn MessageGateway>, whatsapp: Arc<dyn MessageGateway>) -> Self {
        Self { email, whatsapp }
    }
}

#[async_trait]
impl MessageGateway for ChannelRouter {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        match message.channel {
            Channel::Email => self.email.send(message).await,
            Channel::WhatsApp => self.whatsapp.send(message).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::message_gateway::FakeMessageGateway;
    use crate::enterprise::value_objects::delivery::template::Template;

    fn message(channel: Channel, destination: &str) -> Message {
        Message {
            channel,
            destination: destination.to_string(),
            template: Template::MemberAdded,
            subject: None,
            body: "Olá".to_string(),
        }
    }

    #[tokio::test]
    async fn forwards_each_message_to_the_gateway_of_its_channel() {
        let email = Arc::new(FakeMessageGateway::default());
        let whatsapp = Arc::new(FakeMessageGateway::default());
        let router = ChannelRouter::new(email.clone(), whatsapp.clone());

        router
            .send(&message(Channel::Email, "ana@example.com"))
            .await
            .unwrap();
        router
            .send(&message(Channel::WhatsApp, "+5514999999999"))
            .await
            .unwrap();

        assert_eq!(email.sent().len(), 1);
        assert_eq!(email.sent()[0].destination, "ana@example.com");
        assert_eq!(whatsapp.sent().len(), 1);
        assert_eq!(whatsapp.sent()[0].destination, "+5514999999999");
    }

    #[tokio::test]
    async fn returns_what_the_channel_gateway_returns() {
        let router = ChannelRouter::new(
            Arc::new(FakeMessageGateway::default()),
            Arc::new(FakeMessageGateway::failing_after(0)),
        );

        assert_eq!(
            router
                .send(&message(Channel::Email, "ana@example.com"))
                .await
                .unwrap(),
            Some("provider-1".to_string())
        );
        assert!(matches!(
            router
                .send(&message(Channel::WhatsApp, "+5514999999999"))
                .await,
            Err(UseCaseError::Gateway { .. })
        ));
    }
}
