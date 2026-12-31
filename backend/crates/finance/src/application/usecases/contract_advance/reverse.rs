use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_person;
use crate::application::repositories::traits::contract_repository::ContractAdvanceLine;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Repositories, period_lock, rule};
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;

pub struct ReverseAdvanceRequest {
    pub id: Uuid,
    pub reason: String,
}

fn already_reversed() -> UseCaseError {
    rule(
        "contract_advance_reversed",
        "Esse adiantamento já foi estornado.",
    )
}

/// The advance stays in the history. Its entry leaves the account, except one that was only linked.
/// It works with the advances turned off, so nothing that was done stays without a way back.
pub struct ReverseAdvanceUseCase {
    repositories: Repositories,
}

impl ReverseAdvanceUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReverseAdvanceRequest,
    ) -> Result<ContractAdvanceLine, UseCaseError> {
        let user_id = require_person(actor, "settlement:delete")?;
        let reason = NotChargedReason::parse_reversal(&request.reason)?;
        let company_id = actor.company_id();
        let mut line = self
            .repositories
            .contracts
            .advance(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract_advance"))?;
        if !line.advance.is_live() {
            return Err(already_reversed());
        }
        if line.moves.iter().any(|used| used.entry.is_live()) {
            return Err(rule(
                "contract_advance_in_use",
                "Desfaça os abatimentos e as devoluções deste adiantamento antes.",
            ));
        }
        line.advance.reverse(user_id, reason.as_str());

        let contract = self
            .repositories
            .contracts
            .find_many(company_id, &[line.advance.contract_id])
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("contract"))?;
        let action = ActionPerformed::new(
            actor,
            "finance.contract_advance.reverse",
            "contract",
            contract.id(),
        )
        .after(json!({
            "advance_id": line.advance.id,
            "amount": line.advance.amount,
            "transaction_id": line.advance.transaction_id,
            "transaction_kept": line.advance.linked,
            "reversal_reason": reason.as_str(),
        }))
        .personal_fields(["/reversal_reason"])
        .read_permission("title:read")
        .subject_ids([contract.partner_id()]);
        let mut changes = Changes::audited(action);
        changes
            .contract_advances
            .push(Stored::Changed(line.advance.clone()));
        if !line.advance.linked {
            let mut transaction = self
                .repositories
                .transactions
                .find(company_id, line.advance.transaction_id)
                .await?
                .ok_or_else(already_reversed)?;
            transaction.remove();
            changes.transactions.push(Stored::Changed(transaction));
        }
        period_lock::commit(&self.repositories, changes).await?;
        Ok(line)
    }
}
