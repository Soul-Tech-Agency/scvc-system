use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    EmployeeSalaryLaunchWithdrawn, Event, EventEnvelope, EventSubscriber, InboxEntry,
};

use crate::application::usecases::employee_payment::scheduled_salary::{
    CancelScheduledSalaryRequest, CancelScheduledSalaryUseCase,
};

pub struct EmployeeSalaryLaunchWithdrawnSubscriber {
    usecase: CancelScheduledSalaryUseCase,
}

impl EmployeeSalaryLaunchWithdrawnSubscriber {
    pub fn new(usecase: CancelScheduledSalaryUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for EmployeeSalaryLaunchWithdrawnSubscriber {
    fn name(&self) -> &'static str {
        "finance.EmployeeSalaryLaunchWithdrawn"
    }

    fn event_type(&self) -> &'static str {
        EmployeeSalaryLaunchWithdrawn::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: EmployeeSalaryLaunchWithdrawn = event
            .decode()
            .map_err(|_| "could not decode the EmployeeSalaryLaunchWithdrawn payload")?;

        let outcome = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                CancelScheduledSalaryRequest {
                    launch_id: payload.launch_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            outcome = ?outcome,
            "EmployeeSalaryLaunchWithdrawn handled"
        );
        Ok(())
    }
}
