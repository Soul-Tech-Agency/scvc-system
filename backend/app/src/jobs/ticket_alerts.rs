use std::time::Duration;

use async_trait::async_trait;
use shared_kernel::{Caller, UseCaseError};
use weighing::{AlertAwaitingTicketsRequest, AlertAwaitingTicketsUseCase};

use super::{HOURLY, Job};

pub struct TicketAlertsJob {
    usecase: AlertAwaitingTicketsUseCase,
}

impl TicketAlertsJob {
    pub fn new(usecase: AlertAwaitingTicketsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl Job for TicketAlertsJob {
    fn name(&self) -> &'static str {
        "ticket_alerts"
    }

    fn lock_key(&self) -> i64 {
        0x5343_5643_0006
    }

    fn period(&self) -> Duration {
        HOURLY
    }

    async fn run(&self) -> Result<String, UseCaseError> {
        let response = self
            .usecase
            .handle(&Caller::system(None), AlertAwaitingTicketsRequest)
            .await?;
        Ok(format!(
            "alerted {} scales about {} tickets",
            response.scales, response.tickets
        ))
    }
}
