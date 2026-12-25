use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::idempotency::{Attempt, Stored};

#[async_trait]
pub trait WriteIdempotencyRepository: Send + Sync {
    async fn find(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    async fn sweep(&self) -> Result<u64, RepositoryError>;
}
