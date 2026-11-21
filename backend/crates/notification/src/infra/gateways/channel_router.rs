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
    use crate::application::gateways::fakes::FakeMessageGateway;
    use crate::enterprise::value_objects::Template;

    fn message(channel: Channel) -> Message {
        Message {
            channel,
            destination: "x".into(),
            template: Template::MemberAdded,
            subject: None,
            body: "corpo".into(),
        }
    }

    #[tokio::test]
    async fn forwards_each_message_by_its_channel() {
        let email = FakeMessageGateway::new();
        let whatsapp = FakeMessageGateway::new();
        let router = ChannelRouter::new(email.clone(), whatsapp.clone());

        router.send(&message(Channel::Email)).await.unwrap();
        router.send(&message(Channel::WhatsApp)).await.unwrap();
        router.send(&message(Channel::WhatsApp)).await.unwrap();

        assert_eq!(email.sent().len(), 1);
        assert_eq!(whatsapp.sent().len(), 2);
        assert!(
            whatsapp
                .sent()
                .iter()
                .all(|s| s.channel == Channel::WhatsApp)
        );
    }

    #[tokio::test]
    async fn returns_the_gateways_error() {
        let whatsapp = FakeMessageGateway::new();
        whatsapp.fail_on(Some(Channel::WhatsApp));
        let router = ChannelRouter::new(FakeMessageGateway::new(), whatsapp);

        assert!(matches!(
            router.send(&message(Channel::WhatsApp)).await,
            Err(UseCaseError::Gateway { .. })
        ));
    }
}
