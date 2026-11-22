use std::time::Duration;

use async_trait::async_trait;
use party::{StartScheduledUserPurgesRequest, StartScheduledUserPurgesUseCase};
use shared_kernel::{Caller, UseCaseError};

use super::{EVERY_MINUTE, Job};

pub struct ScheduledUserPurgesJob {
    usecase: StartScheduledUserPurgesUseCase,
}

impl ScheduledUserPurgesJob {
    pub fn new(usecase: StartScheduledUserPurgesUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl Job for ScheduledUserPurgesJob {
    fn name(&self) -> &'static str {
        "scheduled_user_purges"
    }

    fn lock_key(&self) -> i64 {
        0x5343_5643_0016
    }

    fn period(&self) -> Duration {
        EVERY_MINUTE
    }

    async fn run(&self) -> Result<String, UseCaseError> {
        let response = self
            .usecase
            .handle(&Caller::system(None), StartScheduledUserPurgesRequest)
            .await?;
        Ok(format!(
            "purged {} users, canceled {} requests",
            response.purged, response.canceled
        ))
    }
}
