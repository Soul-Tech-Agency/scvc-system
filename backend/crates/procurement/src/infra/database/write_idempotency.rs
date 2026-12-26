use shared_kernel::RepositoryError;
use shared_kernel::idempotency::{self, Attempt, Stored};
use sqlx::PgPool;

pub(super) const WRITE_IDEMPOTENCY: &str = "procurement.write_idempotency";

pub(super) async fn find(
    pool: &PgPool,
    attempt: &Attempt,
) -> Result<Option<Stored>, RepositoryError> {
    let mut conn = pool.acquire().await?;
    idempotency::find(&mut conn, WRITE_IDEMPOTENCY, attempt).await
}

/// Forgets the keys of every company older than 7 days.
pub async fn sweep_write_idempotency(pool: &PgPool) -> Result<u64, RepositoryError> {
    let mut conn = pool.acquire().await?;
    idempotency::sweep(&mut conn, WRITE_IDEMPOTENCY).await
}
