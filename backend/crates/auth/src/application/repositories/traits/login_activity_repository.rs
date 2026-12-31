use async_trait::async_trait;
use shared_kernel::RepositoryError;

use crate::enterprise::entities::login_activity::{LoginActivity, Tried};

#[async_trait]
pub trait LoginActivityRepository: Send + Sync {
    /// Records the try and counts it. A try of a locked source leaves no row, so insisting never
    /// extends the lock.
    async fn record_try(&self, activity: &LoginActivity) -> Result<Tried, RepositoryError>;
}
