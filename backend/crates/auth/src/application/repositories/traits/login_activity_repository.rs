use async_trait::async_trait;
use shared_kernel::RepositoryError;

use crate::enterprise::entities::login_activity::{CodeRequest, LoginActivity, Tried};

#[async_trait]
pub trait LoginActivityRepository: Send + Sync {
    /// Records the try and counts it. A try of a locked source leaves no row, so insisting never
    /// extends the lock.
    async fn record_try(&self, activity: &LoginActivity) -> Result<Tried, RepositoryError>;

    /// Whether the source of the try is locked. It records nothing.
    async fn is_source_locked(&self, activity: &LoginActivity) -> Result<bool, RepositoryError>;

    /// Records the request; `false` when its source already made as many as it may, and then it
    /// leaves no row.
    async fn record_code_request(&self, request: &CodeRequest) -> Result<bool, RepositoryError>;
}
