use std::time::Duration;

use async_trait::async_trait;
use audit::UngroupPurgedUsersUseCase;
use shared_kernel::{Caller, UseCaseError};

use super::{DAILY, Job};

pub struct AuditUngroupJob {
    usecase: UngroupPurgedUsersUseCase,
}

impl AuditUngroupJob {
    pub fn new(usecase: UngroupPurgedUsersUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl Job for AuditUngroupJob {
    fn name(&self) -> &'static str {
        "audit_ungroup"
    }

    fn lock_key(&self) -> i64 {
        0x5343_5643_0015
    }

    fn period(&self) -> Duration {
        DAILY
    }

    async fn run(&self) -> Result<String, UseCaseError> {
        let response = self.usecase.handle(&Caller::system(None)).await?;
        Ok(format!(
            "ungrouped {} users and {} partners, {} request records, {} change records; skipped {}; kept only the month in {} request records and {} change records",
            response.users,
            response.partners,
            response.request_records,
            response.change_records,
            response.skipped,
            response.truncated_request_records,
            response.truncated_change_records
        ))
    }
}
