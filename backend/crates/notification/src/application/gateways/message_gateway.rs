use std::fmt;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Channel;

use crate::enterprise::value_objects::Template;

pub struct Message {
    pub channel: Channel,
    pub destination: String,
    pub template: Template,
    pub subject: Option<String>,
    pub body: String,
}

impl fmt::Debug for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Message")
            .field("channel", &self.channel)
            .field("template", &self.template)
            .finish_non_exhaustive()
    }
}

#[async_trait]
pub trait MessageGateway: Send + Sync {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError>;
}
