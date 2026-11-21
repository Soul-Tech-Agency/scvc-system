use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::UseCaseError;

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
        let _ = (&self.email, &self.whatsapp);
        let _ = message;
        todo!()
    }
}
