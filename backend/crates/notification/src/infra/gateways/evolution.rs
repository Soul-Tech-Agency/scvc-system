use std::error::Error;
use std::fmt;

use async_trait::async_trait;
use shared_kernel::UseCaseError;

use crate::application::gateways::message_gateway::{Message, MessageGateway};

pub struct EvolutionConfig {
    pub api_url: String,
    pub instance: String,
    pub instance_token: String,
}

impl fmt::Debug for EvolutionConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EvolutionConfig")
            .field("api_url", &self.api_url)
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}

pub struct EvolutionGateway {}

impl EvolutionGateway {
    pub fn new(config: EvolutionConfig) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let _ = config;
        todo!()
    }
}

#[async_trait]
impl MessageGateway for EvolutionGateway {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        let _ = message;
        todo!()
    }
}
