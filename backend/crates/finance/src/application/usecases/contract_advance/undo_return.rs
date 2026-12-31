use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_person;
use crate::application::repositories::traits::contract_repository::ContractAdvanceLine;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, period_lock, rule};
use crate::enterprise::entities::contract_advance::AdvanceMoveTarget;
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;

pub struct UndoReturnRequest {
    pub id: Uuid,
    pub reason: String,
}

fn already_reversed() -> UseCaseError {
    rule(
        "contract_advance_return_reversed",
        "Essa devolução já foi estornada.",
    )
}

/// The entry leaves the account and the balance comes back; the return stays in the history. It
/// works with the advances turned off, so nothing that was done stays without a way back.
pub struct UndoReturnUseCase {
    repositories: Repositories,
}

impl UndoReturnUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoReturnRequest,
    ) -> Result<ContractAdvanceLine, UseCaseError> {
        let user_id = require_person(actor, "settlement:delete")?;
        let reason = NotChargedReason::parse_reversal(&request.reason)?;
        let company_id = actor.company_id();
        let mut line = self
            .repositories
            .contracts
            .advance_of_return(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract_advance_return"))?;
        let entry = line
            .moves
            .iter_mut()
            .map(|used| &mut used.entry)
            .find(|entry| entry.id == request.id)
            .ok_or(UseCaseError::NotFound("contract_advance_return"))?;
        let AdvanceMoveTarget::Return { transaction_id } = entry.target else {
            return Err(UseCaseError::NotFound("contract_advance_return"));
        };
        if !entry.is_live() {
            return Err(already_reversed());
        }
        entry.reverse(user_id, reason.as_str());
        let entry = entry.clone();
        let mut transaction = self
            .repositories
            .transactions
            .find(company_id, transaction_id)
            .await?
            .ok_or_else(already_reversed)?;
        transaction.remove();

        let contract_id = line.advance.contract_id;
        let people = self
            .repositories
            .contracts
            .people(company_id, &[contract_id])
            .await?;
        let action = ActionPerformed::new(
            actor,
            "finance.contract_advance.undo_return",
            "contract",
            contract_id,
        )
        .after(json!({
            "advance_id": line.advance.id,
            "amount": entry.amount,
            "transaction_id": transaction_id,
            "reversal_reason": reason.as_str(),
        }))
        .personal_fields(["/reversal_reason"])
        .read_permission("title:read")
        .subject_ids(people);
        let mut changes = Changes::audited(action);
        changes.contract_advance_moves.push(Stored::Changed(entry));
        changes.transactions.push(Stored::Changed(transaction));
        period_lock::commit(&self.repositories, changes).await?;
        Ok(line)
    }
}
