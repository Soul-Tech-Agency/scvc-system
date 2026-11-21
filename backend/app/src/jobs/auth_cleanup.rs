use std::time::Duration;

use async_trait::async_trait;
use auth::{CleanUpRequest, CleanUpUseCase};
use shared_kernel::{Caller, RepositoryError, UseCaseError, outbox};
use sqlx::PgPool;

use super::{DAILY, Job};

pub struct AuthCleanupJob {
    pool: PgPool,
    usecase: CleanUpUseCase,
}

impl AuthCleanupJob {
    pub fn new(pool: PgPool, usecase: CleanUpUseCase) -> Self {
        Self { pool, usecase }
    }

    async fn expire_sensitive_events(&self) -> Result<u64, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let expired = outbox::expire_sensitive(&mut tx).await?;
        tx.commit().await?;
        Ok(expired)
    }
}

#[async_trait]
impl Job for AuthCleanupJob {
    fn name(&self) -> &'static str {
        "auth_cleanup"
    }

    fn lock_key(&self) -> i64 {
        0x5343_5643_0003
    }

    fn period(&self) -> Duration {
        DAILY
    }

    async fn run(&self) -> Result<String, UseCaseError> {
        let response = self
            .usecase
            .handle(&Caller::system(None), CleanUpRequest)
            .await?;
        let expired = self.expire_sensitive_events().await?;
        Ok(format!(
            "deleted {} codes and {} sessions, cleared {} expired sensitive events",
            response.codes, response.sessions, expired
        ))
    }
}
