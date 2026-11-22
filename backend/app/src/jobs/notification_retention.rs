use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use notification::{PurgeOldDeliveriesRequest, PurgeOldDeliveriesUseCase};
use shared_kernel::{Caller, UseCaseError};

use super::{DAILY, Job};

pub struct NotificationRetentionJob {
    usecase: PurgeOldDeliveriesUseCase,
}

impl NotificationRetentionJob {
    pub fn new(usecase: PurgeOldDeliveriesUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl Job for NotificationRetentionJob {
    fn name(&self) -> &'static str {
        "notification_retention"
    }

    fn lock_key(&self) -> i64 {
        0x5343_5643_0014
    }

    fn period(&self) -> Duration {
        DAILY
    }

    async fn run(&self) -> Result<String, UseCaseError> {
        let response = self
            .usecase
            .handle(
                &Caller::system(None),
                PurgeOldDeliveriesRequest { now: Utc::now() },
            )
            .await?;
        Ok(format!("deleted {} deliveries", response.deliveries))
    }
}
