use std::time::Duration;

use async_trait::async_trait;
use audit::{EnsurePartitionsRequest, EnsurePartitionsUseCase};
use shared_kernel::{Caller, UseCaseError};

use super::{DAILY, Job};

pub struct AuditPartitionsJob {
    usecase: EnsurePartitionsUseCase,
}

impl AuditPartitionsJob {
    pub fn new(usecase: EnsurePartitionsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl Job for AuditPartitionsJob {
    fn name(&self) -> &'static str {
        "audit_partitions"
    }

    fn lock_key(&self) -> i64 {
        0x5343_5643_0004
    }

    fn period(&self) -> Duration {
        DAILY
    }

    fn runs_at_startup(&self) -> bool {
        true
    }

    async fn run(&self) -> Result<String, UseCaseError> {
        let response = self
            .usecase
            .handle(&Caller::system(None), EnsurePartitionsRequest)
            .await?;
        Ok(format!("created {} partitions", response.created))
    }
}
