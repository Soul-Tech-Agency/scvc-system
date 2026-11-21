use std::error::Error;
use std::fmt;

use async_trait::async_trait;
use shared_kernel::UseCaseError;

use crate::application::gateways::message_gateway::{Message, MessageGateway};

pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub from: String,
}

impl fmt::Debug for SmtpConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmtpConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

pub struct SmtpGateway {}

impl SmtpGateway {
    pub fn new(config: SmtpConfig) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let _ = config;
        todo!()
    }
}

#[async_trait]
impl MessageGateway for SmtpGateway {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        let _ = message;
        todo!()
    }
}
