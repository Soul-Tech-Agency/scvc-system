use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    CONTRACT_ADVANCE_ACTIVE, balance, cash_account, entry_description, require_person, unavailable,
};
use crate::application::repositories::traits::contract_repository::ContractAdvanceLine;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{
    Repositories, attempt_of, brl, invalid, period_lock, record_removed,
};
use crate::enterprise::entities::contract_advance::{
    AdvanceMoveTarget, ContractAdvanceMove, return_direction,
};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::calendar::format_date;

pub struct GiveBackAdvanceRequest {
    pub contract_id: Uuid,
    pub account_id: Uuid,
    pub amount: i64,
    pub returned_on: NaiveDate,
    pub retry: Option<RequestKey>,
}

pub struct GiveBackAdvanceResponse {
    /// The advance the money was of, with the return in it.
    pub data: ContractAdvanceLine,
    /// An earlier request with the same key gave it back; this one saved nothing.
    pub replayed: bool,
}

/// The money left of an advance moves back, as an ordinary entry of the advance's category. One
/// entry is of one advance, so each return takes from the oldest with a balance.
pub struct GiveBackAdvanceUseCase {
    repositories: Repositories,
    active: bool,
}

impl GiveBackAdvanceUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            active: CONTRACT_ADVANCE_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GiveBackAdvanceRequest,
    ) -> Result<GiveBackAdvanceResponse, UseCaseError> {
        let user_id = require_person(actor, "settlement:create")?;
        if !self.active {
            return Err(unavailable());
        }
        let attempt = attempt_of(actor, request.retry.as_ref())?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        let replayed = matches!(outcome, Outcome::Replayed(_));
        let (Outcome::Saved(id) | Outcome::Replayed(id)) = outcome;
        Ok(GiveBackAdvanceResponse {
            data: self
                .repositories
                .contracts
                .advance(actor.company_id(), id)
                .await?
                .ok_or_else(record_removed)?,
            replayed,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &GiveBackAdvanceRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Uuid, UseCaseError> {
        if request.amount <= 0 {
            return Err(invalid("amount", "Informe um valor maior que zero."));
        }
        capped_money("amount", request.amount)?;
        let company_id = actor.company_id();
        let contract = self
            .repositories
            .contracts
            .find(company_id, request.contract_id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        let account = cash_account(
            &self.repositories,
            company_id,
            request.account_id,
            ("returned_on", request.returned_on),
            "Escolha uma conta de banco ou caixa. Devolução não passa por cartão.",
        )
        .await?;
        let lines = self
            .repositories
            .contracts
            .advances(company_id, &[contract.id()])
            .await?;
        let balance_before = balance(&lines);
        let oldest = lines.iter().find(|line| line.balance() > 0);
        let Some(line) = oldest.filter(|_| request.amount <= balance_before) else {
            return Err(invalid("amount", "O valor passa do saldo do adiantamento."));
        };
        if request.amount > line.balance() {
            return Err(invalid(
                "amount",
                &format!(
                    "Cada devolução é de um adiantamento, começando pelo mais antigo, que tem {} de saldo. Registre esse valor e depois o resto em outra devolução.",
                    brl(line.balance())
                ),
            ));
        }
        if request.returned_on < line.paid_on {
            return Err(invalid(
                "returned_on",
                &format!(
                    "O adiantamento é de {}, e a devolução não pode ser antes dele. Confira a data.",
                    format_date(line.paid_on)
                ),
            ));
        }
        let paid = self
            .repositories
            .transactions
            .find(company_id, line.advance.transaction_id)
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;
        let transaction = Transaction::new(TransactionDraft {
            company_id,
            account_id: account.id(),
            direction: return_direction(contract.kind()),
            amount: request.amount,
            occurred_on: request.returned_on,
            description: &entry_description("Devolução de adiantamento", &contract),
            origin: paid.origin(),
        })?;
        let entry = ContractAdvanceMove {
            id: Uuid::now_v7(),
            company_id,
            advance_id: line.advance.id,
            target: AdvanceMoveTarget::Return {
                transaction_id: transaction.id(),
            },
            amount: request.amount,
            moved_on: request.returned_on,
            created_by: user_id,
            created_at: shared_kernel::now(),
            reversed: None,
        };

        let people = self
            .repositories
            .contracts
            .people(company_id, &[contract.id()])
            .await?;
        let action = ActionPerformed::new(
            actor,
            "finance.contract_advance.give_back",
            "contract",
            contract.id(),
        )
        .after(json!({
            "advance_id": line.advance.id,
            "amount": entry.amount,
            "transaction": transaction_json(&transaction),
            "balance_before": balance_before,
            "balance_after": balance_before - entry.amount,
        }))
        .personal_fields(["/transaction/description"])
        .read_permission("title:read")
        .subject_ids(people);
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), line.advance.id));
        changes.transactions.push(Stored::New(transaction));
        changes.contract_advance_moves.push(Stored::New(entry));
        period_lock::commit(&self.repositories, changes).await?;
        Ok(line.advance.id)
    }
}

#[cfg(test)]
impl GiveBackAdvanceUseCase {
    /// Lets the tests give an advance back while a release has it off.
    pub fn allowing_advances(mut self) -> Self {
        self.active = true;
        self
    }
}
