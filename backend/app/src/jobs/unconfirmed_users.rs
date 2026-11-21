use std::time::Duration;

use async_trait::async_trait;
use party::{PurgeUnconfirmedUsersRequest, PurgeUnconfirmedUsersUseCase};
use shared_kernel::{Caller, UseCaseError};

use super::{DAILY, Job};

pub struct UnconfirmedUsersJob {
    usecase: PurgeUnconfirmedUsersUseCase,
}

impl UnconfirmedUsersJob {
    pub fn new(usecase: PurgeUnconfirmedUsersUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl Job for UnconfirmedUsersJob {
    fn name(&self) -> &'static str {
        "unconfirmed_users"
    }

    fn lock_key(&self) -> i64 {
        0x5343_5643_0002
    }

    fn period(&self) -> Duration {
        DAILY
    }

    async fn run(&self) -> Result<String, UseCaseError> {
        let response = self
            .usecase
            .handle(&Caller::system(None), PurgeUnconfirmedUsersRequest)
            .await?;
        Ok(format!("purged {} users", response.purged))
    }
}
