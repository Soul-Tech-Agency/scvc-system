use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::idempotency::{self, Attempt, Stored};
use sqlx::PgPool;

use super::WRITE_IDEMPOTENCY;
use crate::application::repositories::traits::write_idempotency_repository::WriteIdempotencyRepository;

pub struct PgWriteIdempotencyRepository {
    pool: PgPool,
}

impl PgWriteIdempotencyRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl WriteIdempotencyRepository for PgWriteIdempotencyRepository {
    async fn find(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        idempotency::find(&mut conn, WRITE_IDEMPOTENCY, attempt).await
    }

    async fn sweep(&self) -> Result<u64, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        idempotency::sweep(&mut conn, WRITE_IDEMPOTENCY).await
    }
}
