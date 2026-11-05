use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    EmployeeSalaryLaunchRequested, Event, EventEnvelope, EventSubscriber, InboxEntry,
};

use crate::application::usecases::employee_payment::scheduled_salary::{
    RegisterScheduledSalaryRequest, RegisterScheduledSalaryUseCase,
};

pub struct EmployeeSalaryLaunchRequestedSubscriber {
    usecase: RegisterScheduledSalaryUseCase,
}

impl EmployeeSalaryLaunchRequestedSubscriber {
    pub fn new(usecase: RegisterScheduledSalaryUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for EmployeeSalaryLaunchRequestedSubscriber {
    fn name(&self) -> &'static str {
        "finance.EmployeeSalaryLaunchRequested"
    }

    fn event_type(&self) -> &'static str {
        EmployeeSalaryLaunchRequested::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: EmployeeSalaryLaunchRequested = event
            .decode()
            .map_err(|_| "could not decode the EmployeeSalaryLaunchRequested payload")?;

        let outcome = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RegisterScheduledSalaryRequest {
                    launch_id: payload.launch_id,
                    partner_id: payload.partner_id,
                    reference_month: payload.reference_month,
                    amount: payload.amount,
                    due_on: payload.due_on,
                    category_id: payload.category_id,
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
            "EmployeeSalaryLaunchRequested handled"
        );
        Ok(())
    }
}
