use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{CONTRACT_ADVANCE_ACTIVE, left_to_advance, require_person, unavailable};
use crate::application::repositories::traits::contract_repository::ContractAdvanceLine;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::contract::kind_name;
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{
    Repositories, attempt_of, brl, invalid, period_lock, record_removed, rule, system_category,
};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_advance::{ContractAdvance, advance_direction};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct RegisterAdvanceRequest {
    pub contract_id: Uuid,
    pub account_id: Uuid,
    pub amount: i64,
    pub paid_on: NaiveDate,
    pub notes: Option<String>,
    /// The person saw that it passes what the contract is still worth and goes on anyway.
    pub above_contract_confirmed: bool,
    pub retry: Option<RequestKey>,
}

pub struct RegisterAdvanceResponse {
    pub data: ContractAdvanceLine,
    /// The advance an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

/// The money moves now, as an ordinary entry of the grain's category; no bill is created.
pub struct RegisterAdvanceUseCase {
    repositories: Repositories,
    active: bool,
}

fn description(contract: &Contract) -> String {
    let number = contract
        .number()
        .map(ContractNumber::as_str)
        .map(|number| format!(" {number}"))
        .unwrap_or_default();
    format!(
        "Adiantamento do contrato de {}{number}",
        kind_name(contract.kind())
    )
}

impl RegisterAdvanceUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            active: CONTRACT_ADVANCE_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterAdvanceRequest,
    ) -> Result<RegisterAdvanceResponse, UseCaseError> {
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
        match outcome {
            Outcome::Saved(data) => Ok(RegisterAdvanceResponse {
                data,
                replayed: false,
            }),
            Outcome::Replayed(id) => Ok(RegisterAdvanceResponse {
                data: self
                    .repositories
                    .contracts
                    .advance(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?,
                replayed: true,
            }),
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &RegisterAdvanceRequest,
        attempt: Option<&Attempt>,
    ) -> Result<ContractAdvanceLine, UseCaseError> {
        capped_money("amount", request.amount)?;
        let company_id = actor.company_id();
        let contract = self
            .repositories
            .contracts
            .find(company_id, request.contract_id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        contract.check_open()?;
        let account = self
            .repositories
            .accounts
            .find(company_id, request.account_id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))?;
        if account.kind() == AccountKind::Card {
            return Err(invalid(
                "account_id",
                "Escolha uma conta de banco ou caixa. Adiantamento não é pago com cartão.",
            ));
        }
        account.check_date(request.paid_on, "paid_on")?;
        let category = match contract.kind() {
            ContractKind::Purchase => SystemCategory::GrainPurchase,
            ContractKind::Sale => SystemCategory::GrainSale,
        };
        let category = system_category(&self.repositories, actor, category).await?;
        let transaction = Transaction::new(TransactionDraft {
            company_id,
            account_id: account.id(),
            direction: advance_direction(contract.kind()),
            amount: request.amount,
            occurred_on: request.paid_on,
            description: &description(&contract),
            origin: TransactionOrigin::Manual(category.id()),
        })?;
        let advance =
            ContractAdvance::register(&contract, &transaction, request.notes.as_deref(), user_id)?;
        if !request.above_contract_confirmed
            && let Some(left) = left_to_advance(&self.repositories, &contract).await?
            && request.amount > left
        {
            return Err(rule(
                "advance_above_contract",
                &format!(
                    "Este adiantamento passa em {} o que falta do contrato. Confirme para registrar assim.",
                    brl(request.amount - left)
                ),
            ));
        }

        let people = self
            .repositories
            .contracts
            .people(company_id, &[contract.id()])
            .await?;
        let action = ActionPerformed::new(
            actor,
            "finance.contract_advance.register",
            "contract",
            contract.id(),
        )
        .after(json!({
            "advance_id": advance.id,
            "amount": advance.amount,
            "notes": advance.notes,
            "transaction": transaction_json(&transaction),
        }))
        .personal_fields(["/notes", "/transaction/description"])
        .subject_ids(people);
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), advance.id));
        changes.transactions.push(Stored::New(transaction.clone()));
        changes.contract_advances.push(Stored::New(advance.clone()));
        changes.touched_contracts.push(contract);
        period_lock::commit(&self.repositories, changes).await?;
        Ok(ContractAdvanceLine {
            advance,
            paid_on: transaction.occurred_on(),
            account_id: transaction.account_id(),
            moves: Vec::new(),
        })
    }
}

#[cfg(test)]
impl RegisterAdvanceUseCase {
    /// Lets the tests register an advance while a release has it off.
    pub fn allowing_advances(mut self) -> Self {
        self.active = true;
        self
    }
}
