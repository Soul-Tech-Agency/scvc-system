use std::fmt;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Channel;

use crate::enterprise::value_objects::delivery::template::Template;

#[derive(Clone, PartialEq, Eq)]
pub struct Message {
    pub channel: Channel,
    pub destination: String,
    pub template: Template,
    pub subject: Option<String>,
    pub body: String,
}

impl fmt::Debug for Message {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Message")
            .field("channel", &self.channel)
            .field("template", &self.template)
            .finish_non_exhaustive()
    }
}

#[async_trait]
pub trait MessageGateway: Send + Sync {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_hides_the_destination_and_the_text() {
        let message = Message {
            channel: Channel::Email,
            destination: "ana@example.com".to_string(),
            template: Template::LoginCode,
            subject: Some("Seu código de acesso: 123456".to_string()),
            body: "Use o código 123456".to_string(),
        };

        let debug = format!("{message:?}");

        assert!(!debug.contains("ana@example.com"));
        assert!(!debug.contains("123456"));
        assert!(debug.contains("LoginCode"));
    }
}
