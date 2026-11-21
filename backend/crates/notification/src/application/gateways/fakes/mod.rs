use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Channel;

use crate::application::gateways::message_gateway::{Message, MessageGateway};
use crate::enterprise::value_objects::Template;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sent {
    pub(crate) channel: Channel,
    pub(crate) destination: String,
    pub(crate) template: Template,
    pub(crate) subject: Option<String>,
    pub(crate) body: String,
}

#[derive(Default)]
pub(crate) struct FakeMessageGateway {
    sent: Mutex<Vec<Sent>>,
    failing: Mutex<Option<Channel>>,
}

impl FakeMessageGateway {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn sent(&self) -> Vec<Sent> {
        self.sent.lock().unwrap().clone()
    }

    pub(crate) fn fail_on(&self, channel: Option<Channel>) {
        *self.failing.lock().unwrap() = channel;
    }
}

#[async_trait]
impl MessageGateway for FakeMessageGateway {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        if *self.failing.lock().unwrap() == Some(message.channel) {
            return Err(UseCaseError::Gateway {
                service: "fake",
                source: "send failed".into(),
            });
        }
        let mut sent = self.sent.lock().unwrap();
        sent.push(Sent {
            channel: message.channel,
            destination: message.destination.clone(),
            template: message.template,
            subject: message.subject.clone(),
            body: message.body.clone(),
        });
        Ok(Some(format!("msg-{}", sent.len())))
    }
}
