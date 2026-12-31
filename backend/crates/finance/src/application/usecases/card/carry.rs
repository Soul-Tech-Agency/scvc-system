use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::charge::CardEntryResponse;
use super::{bill_touches, bills_of, card_of_entry, entry_json, open_changed, shown};
use crate::application::repositories::traits::credit_card_repository::{
    BILL_OPEN_CHANGED, CardCarry,
};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::{Repositories, attempt_of, invalid, period_lock, rule};
use crate::enterprise::entities::credit_card::CardEntry;
use crate::enterprise::value_objects::calendar::today;

pub struct CarryCardBillRequest {
    pub bill_id: Uuid,
    /// The next bills that receive an equal part each.
    pub parts: i16,
    /// What the screen showed as open: all of it is taken.
    pub expected_open_amount: i64,
    pub retry: Option<RequestKey>,
}

pub struct CarryCardBillUseCase {
    repositories: Repositories,
}

impl CarryCardBillUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    /// Takes the rest of a closed bill to the next ones (ADR 0053 D8). No money moves and nothing
    /// is an expense.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: CarryCardBillRequest,
    ) -> Result<CardEntryResponse, UseCaseError> {
        actor.require("settlement:update")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        let (id, replayed) = match outcome {
            Outcome::Saved(id) => (id, false),
            Outcome::Replayed(id) => (id, true),
        };
        Ok(CardEntryResponse {
            data: shown(&self.repositories, actor, id).await?,
            replayed,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &CarryCardBillRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Uuid, UseCaseError> {
        let company_id = actor.company_id();
        let bill = self
            .repositories
            .credit_cards
            .bill(company_id, request.bill_id, &[])
            .await?
            .ok_or(UseCaseError::NotFound("card_bill"))?
            .bill
            .figures;
        let (lock, card) = card_of_entry(&self.repositories, company_id, bill.bill.card_id).await?;
        if today() < bill.bill.closes_on {
            return Err(rule(
                "card_bill_open",
                "Esta fatura ainda não fechou. Só o que falta de uma fatura fechada vai para a próxima.",
            ));
        }
        if bill.open_amount != request.expected_open_amount {
            return Err(open_changed());
        }
        if bill.open_amount == 0 {
            return Err(invalid(
                "expected_open_amount",
                "Esta fatura não tem valor em aberto.",
            ));
        }
        let entry = CardEntry::carry(&card, bill.bill.month, bill.open_amount, request.parts)?;
        let id = entry.id;

        let action = ActionPerformed::new(actor, "finance.card_bill.carry", "card_entry", id)
            .after(json!({
                "from_bill_id": bill.bill.id,
                "amount": bill.open_amount,
                "entry": entry_json(&entry),
            }));
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), id));
        changes.periods.extend(bill_touches(&card, &entry));
        changes.credit.locks.push(lock);
        changes.credit.bills = bills_of(&card, entry.installments.iter().map(|part| part.month));
        changes.credit.carries.push(CardCarry {
            entry,
            from_bill_id: bill.bill.id,
            amount: bill.open_amount,
        });
        period_lock::commit(&self.repositories, changes)
            .await
            .map_err(|error| match &error {
                UseCaseError::Repository(RepositoryError::Conflict(code))
                    if code == BILL_OPEN_CHANGED =>
                {
                    open_changed()
                }
                _ => error,
            })?;
        Ok(id)
    }
}
