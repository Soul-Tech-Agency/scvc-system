pub mod channel_router;
pub mod evolution;
pub mod log;
pub mod smtp;

use std::time::Duration;

use shared_kernel::UseCaseError;

const TIMEOUT: Duration = Duration::from_secs(10);

fn failed(
    service: &'static str,
    source: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> UseCaseError {
    UseCaseError::Gateway {
        service,
        source: source.into(),
    }
}
