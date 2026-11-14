use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    EmployeeSalaryLaunchAmountChanged, Event, EventEnvelope, EventSubscriber, InboxEntry,
};

use crate::application::usecases::employee_payment::scheduled_salary::{
    ChangeScheduledSalaryAmountRequest, ChangeScheduledSalaryAmountUseCase,
};

pub struct EmployeeSalaryLaunchAmountChangedSubscriber {
    usecase: ChangeScheduledSalaryAmountUseCase,
}

impl EmployeeSalaryLaunchAmountChangedSubscriber {
    pub fn new(usecase: ChangeScheduledSalaryAmountUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for EmployeeSalaryLaunchAmountChangedSubscriber {
    fn name(&self) -> &'static str {
        "finance.EmployeeSalaryLaunchAmountChanged"
    }

    fn event_type(&self) -> &'static str {
        EmployeeSalaryLaunchAmountChanged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: EmployeeSalaryLaunchAmountChanged = event
            .decode()
            .map_err(|_| "could not decode the EmployeeSalaryLaunchAmountChanged payload")?;

        let outcome = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ChangeScheduledSalaryAmountRequest {
                    launch_id: payload.launch_id,
                    change_id: payload.change_id,
                    amount: payload.amount,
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
            "EmployeeSalaryLaunchAmountChanged handled"
        );
        Ok(())
    }
}
