use std::time::Duration;

use async_trait::async_trait;
use shared_kernel::{Caller, UseCaseError};
use weighing::{RequestTicketStockRequest, RequestTicketStockUseCase};

use super::{EVERY_MINUTE, Job};

pub struct TicketStockJob {
    usecase: RequestTicketStockUseCase,
}

impl TicketStockJob {
    pub fn new(usecase: RequestTicketStockUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl Job for TicketStockJob {
    fn name(&self) -> &'static str {
        "ticket_stock"
    }

    fn lock_key(&self) -> i64 {
        0x5343_5643_0005
    }

    fn period(&self) -> Duration {
        EVERY_MINUTE
    }

    async fn run(&self) -> Result<String, UseCaseError> {
        let response = self
            .usecase
            .handle(&Caller::system(None), RequestTicketStockRequest)
            .await?;
        Ok(format!(
            "requested stock for {} tickets",
            response.requested
        ))
    }
}
