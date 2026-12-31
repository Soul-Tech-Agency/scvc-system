use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::get::{GetBrokerDebitResponse, detail};
use super::{BROKER_DEBIT_ACTIVE, authorize_decision, decision, waiting};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::{Ports, Repositories, period_lock};
use crate::enterprise::value_objects::offset_reason::BROKER_DEBIT_REASON;

const OWNER_ONLY: &str = "Só o dono da companhia pode recusar a devolução do corretor.";

pub struct DeclineBrokerDebitRequest {
    pub id: Uuid,
    pub version: i64,
    pub reason: String,
}

/// An owner gives up what the broker has to give back: nothing is charged. Final. A removed broker
/// doesn't refuse it, or his debit would wait forever.
pub struct DeclineBrokerDebitUseCase {
    repositories: Repositories,
    ports: Ports,
    active: bool,
}

impl DeclineBrokerDebitUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            active: BROKER_DEBIT_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DeclineBrokerDebitRequest,
    ) -> Result<GetBrokerDebitResponse, UseCaseError> {
        let user_id = authorize_decision(actor)?;
        if !actor.is_owner() {
            return Err(UseCaseError::ForbiddenBecause {
                permission: "owner",
                message: OWNER_ONLY.to_string(),
            });
        }
        if !self.active {
            return Err(UseCaseError::NotFound("broker_debit"));
        }
        let reason = BROKER_DEBIT_REASON.check(&request.reason)?;

        let (line, mut debit, book) =
            waiting(&self.repositories, actor, request.id, request.version).await?;
        let after = json!({
            "contract_id": line.contract_id,
            "amount": debit.amount,
            "reason": reason,
        });
        let declined = decision(actor, "finance.broker_debit.decline", line.broker_id, after)
            .personal_fields(["/reason"]);
        let mut changes = Changes::audited(declined);
        changes
            .broker_debit_events
            .push(debit.decline(reason, user_id));
        changes.touched_contracts.push(book.contract().clone());
        period_lock::commit(&self.repositories, changes).await?;
        detail(&self.repositories, &self.ports, actor, request.id).await
    }
}

#[cfg(test)]
impl DeclineBrokerDebitUseCase {
    /// Lets the tests decline a debit while a release has it off.
    pub fn deciding_debits(mut self) -> Self {
        self.active = true;
        self
    }
}
