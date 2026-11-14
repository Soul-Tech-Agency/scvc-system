use std::sync::Arc;

use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::clock::Clock;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::application::usecases::require_system;
use crate::enterprise::services::salary_ledger::LedgerCommand;

pub struct ReplacedByManualRequest {
    pub launch_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct ReplacedByManualResponse {
    /// `false` when nothing was written: the company is removed, the launch no longer
    /// exists, the event was already processed, or the row was already `withdrawn`.
    pub data: bool,
}

/// `ScheduledSalaryReplacedByManual` (ADR 0015 Change 1, S1b, AC-35): finance canceled a
/// launch because the clerk registered a manual Salário of the same month. The row becomes
/// `withdrawn` and a termination pending on it is superseded. The month is then free in the
/// ledger, and S1's guard keeps skipping it while the manual payment stays registered.
pub struct ReplacedByManualUseCase {
    ledger: Arc<dyn SalaryLedgerRepository>,
    companies: Arc<dyn CompanyDirectory>,
    clock: Arc<dyn Clock>,
}

impl ReplacedByManualUseCase {
    pub fn new(
        ledger: Arc<dyn SalaryLedgerRepository>,
        companies: Arc<dyn CompanyDirectory>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            ledger,
            companies,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReplacedByManualRequest,
    ) -> Result<ReplacedByManualResponse, UseCaseError> {
        require_system(actor)?;
        // A removed company gets no scheduled work: acknowledged, no write.
        if self.companies.find(actor.company_id()).await?.is_none() {
            return Ok(ReplacedByManualResponse { data: false });
        }
        let applied = self
            .ledger
            .answer(
                actor.company_id(),
                &LedgerCommand::ReplacedByManual {
                    launch_id: request.launch_id,
                },
                actor,
                self.clock.now(),
                &request.inbox,
            )
            .await?;
        Ok(ReplacedByManualResponse { data: applied })
    }
}
