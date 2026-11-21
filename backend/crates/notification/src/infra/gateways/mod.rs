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
