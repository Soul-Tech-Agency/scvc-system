use std::time::Duration;

use async_trait::async_trait;
use auth::{CleanUpRequest, CleanUpUseCase};
use shared_kernel::{Caller, UseCaseError};

use super::{DAILY, Job};

pub struct AuthCleanupJob {
    usecase: CleanUpUseCase,
}

impl AuthCleanupJob {
    pub fn new(usecase: CleanUpUseCase) -> Self {
        Self { usecase }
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
        Ok(format!(
            "deleted {} codes and {} sessions",
            response.codes, response.sessions
        ))
    }
}
