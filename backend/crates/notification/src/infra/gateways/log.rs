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
        let _ = message;
        todo!()
    }
}
