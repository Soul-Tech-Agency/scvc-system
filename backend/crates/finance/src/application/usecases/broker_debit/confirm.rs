use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::charge::{Charge, charge};
use super::get::{GetBrokerDebitResponse, detail};
use super::{BROKER_DEBIT_ACTIVE, authorize_decision, changed, decision, waiting};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::brokerage::{Book, bill_months, books_json, write_books};
use crate::application::usecases::{Ports, Repositories, invalid, period_lock, require_partner};
use crate::enterprise::value_objects::calendar::today;

pub struct ConfirmBrokerDebitRequest {
    pub id: Uuid,
    pub version: i64,
    pub due_on: Option<NaiveDate>,
}

/// A person confirms what the broker has to give back: it becomes a receivable. Final: the way out
/// is "Não cobrar" on the receivable.
pub struct ConfirmBrokerDebitUseCase {
    repositories: Repositories,
    ports: Ports,
    active: bool,
}

impl ConfirmBrokerDebitUseCase {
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
        request: ConfirmBrokerDebitRequest,
    ) -> Result<GetBrokerDebitResponse, UseCaseError> {
        let user_id = authorize_decision(actor)?;
        actor.require("title:create")?;
        if !self.active {
            return Err(UseCaseError::NotFound("broker_debit"));
        }
        let due_on = request
            .due_on
            .ok_or_else(|| invalid("due_on", "Informe o vencimento."))?;
        if due_on < today() {
            return Err(invalid(
                "due_on",
                "O vencimento não pode ser antes de hoje.",
            ));
        }

        let (line, mut debit, mut book) =
            waiting(&self.repositories, actor, request.id, request.version).await?;
        require_partner(&self.ports, actor.company_id(), line.broker_id).await?;
        book.recount_debits(&self.repositories).await?;
        if book.has_changes() {
            self.save_recount(actor, line.broker_id, book).await?;
            return Err(changed());
        }

        let contract = book.contract();
        let amount = debit.amount;
        let mut changes = Changes::default();
        let title_id = charge(
            &self.repositories,
            &self.ports,
            actor,
            contract,
            &mut debit,
            Charge {
                broker_id: line.broker_id,
                due_on,
                by: user_id,
            },
            &mut changes,
        )
        .await?;
        let after = json!({
            "contract_id": contract.id(),
            "amount": amount,
            "due_on": due_on,
            "title_id": title_id,
        });
        let confirmed = decision(actor, "finance.broker_debit.confirm", line.broker_id, after);
        changes.actions.insert(0, confirmed);
        changes.touched_contracts.push(contract.clone());
        period_lock::commit(&self.repositories, changes).await?;
        detail(&self.repositories, &self.ports, actor, request.id).await
    }

    /// What the debits are worth now is saved alone, for the person to see before deciding.
    async fn save_recount(
        &self,
        actor: &Actor,
        broker_id: Uuid,
        book: Book,
    ) -> Result<(), UseCaseError> {
        let books = [book];
        let after = json!({ "commissions": books_json(&books) });
        let recount = decision(actor, "finance.broker_debit.recount", broker_id, after);
        let mut changes = Changes::audited(recount);
        changes.periods.extend(bill_months(&books));
        write_books(&books, &mut changes);
        period_lock::commit(&self.repositories, changes).await?;
        Ok(())
    }
}

#[cfg(test)]
impl ConfirmBrokerDebitUseCase {
    /// Lets the tests confirm a debit while a release has it off.
    pub fn deciding_debits(mut self) -> Self {
        self.active = true;
        self
    }
}
