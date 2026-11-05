use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::application::usecases::require_system;
use crate::enterprise::services::salary_ledger::LedgerCommand;

pub struct RecordSalaryAnswerRequest {
    pub command: LedgerCommand,
    pub inbox: InboxEntry,
    /// When finance answered (the event's `occurred_at`): a refusal answered before
    /// the row was last asked is ignored (CR L1).
    pub answered_at: DateTime<Utc>,
}

pub struct RecordSalaryAnswerResponse {
    /// `false` when nothing was written: already processed, or the launch (or its
    /// employee) no longer exists in the event's company.
    pub data: bool,
}

/// Finance's answers to a launch or a withdrawal (`ScheduledSalary*`), as `System`.
pub struct RecordSalaryAnswerUseCase {
    ledger: Arc<dyn SalaryLedgerRepository>,
}

impl RecordSalaryAnswerUseCase {
    pub fn new(ledger: Arc<dyn SalaryLedgerRepository>) -> Self {
        Self { ledger }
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
                request.answered_at,
                &request.inbox,
            )
            .await?;
        Ok(RecordSalaryAnswerResponse { data: applied })
    }
}
