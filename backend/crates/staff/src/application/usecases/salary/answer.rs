use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};

use super::ledger::LedgerCommand;
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::application::usecases::require_system;

pub struct RecordSalaryAnswerRequest {
    pub command: LedgerCommand,
    pub inbox: InboxEntry,
}

pub struct RecordSalaryAnswerResponse {
    /// `false` when nothing was written: already processed, or the launch (or its
    /// employee) no longer exists in the event's company.
    pub data: bool,
}

/// Finance's answers to a launch or a withdrawal (`ScheduledSalary*`), as `System`.
pub struct RecordSalaryAnswerUseCase {
    ledger: Arc<dyn SalaryLedgerRepository>,
    clock: Arc<dyn Clock>,
}

impl RecordSalaryAnswerUseCase {
    pub fn new(ledger: Arc<dyn SalaryLedgerRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { ledger, clock }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RecordSalaryAnswerRequest,
    ) -> Result<RecordSalaryAnswerResponse, UseCaseError> {
        require_system(actor)?;
        if request.command.launch_id().is_none() {
            return Err(UseCaseError::Forbidden("system"));
        }
        let applied = self
            .ledger
            .answer(
                actor.company_id(),
                &request.command,
                actor,
                self.clock.now(),
                &request.inbox,
            )
            .await?;
        Ok(RecordSalaryAnswerResponse { data: applied })
    }
}
