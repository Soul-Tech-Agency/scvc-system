mod channel_router;
mod evolution;
mod log;
mod smtp;

pub use channel_router::ChannelRouter;
pub use evolution::{EvolutionConfig, EvolutionGateway};
pub use log::LogGateway;
pub use smtp::{SmtpConfig, SmtpGateway};

use std::time::Duration;

use shared_kernel::UseCaseError;

const TIMEOUT: Duration = Duration::from_secs(10);

fn gateway_error(
    service: &'static str,
    source: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> UseCaseError {
    UseCaseError::Gateway {
        service,
        source: source.into(),
    }
}

#[cfg(test)]
pub(crate) fn error_chain(error: &UseCaseError) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(current) = source {
        text.push_str(" | ");
        text.push_str(&current.to_string());
        source = current.source();
    }
    text
}

#[cfg(test)]
mod qa_tests {
    #[test]
    fn both_providers_give_up_after_ten_seconds() {
        assert_eq!(super::TIMEOUT, std::time::Duration::from_secs(10));
    }
}
