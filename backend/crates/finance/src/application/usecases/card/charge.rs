use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{before_start, bill_touches, bills_of, card_to_enter, entry_json, shown};
use crate::application::repositories::traits::credit_card_repository::EntryView;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::document::sees_payroll;
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{Repositories, attempt_of, period_lock};
use crate::enterprise::entities::credit_card::CardEntry;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::calendar::check_not_future;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct RegisterChargeRequest {
    pub card_id: Uuid,
    pub amount: i64,
    pub occurred_on: NaiveDate,
    pub description: String,
    pub category_id: Uuid,
    pub retry: RequestKey,
}

/// A charge or a refund saved, or the one an earlier request with the same key saved.
pub struct CardEntryResponse {
    pub data: EntryView,
    pub replayed: bool,
}

pub struct RegisterChargeUseCase {
    repositories: Repositories,
}

impl RegisterChargeUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    /// An expense of its own, on its date, in the bill of that date (ADR 0053 D8).
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterChargeRequest,
    ) -> Result<CardEntryResponse, UseCaseError> {
        actor.require("transaction:create")?;
        let attempt = attempt_of(actor, Some(&request.retry))?;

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
        request: &RegisterChargeRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Uuid, UseCaseError> {
        capped_money("amount", request.amount)?;
        let company_id = actor.company_id();
        let (lock, card) = card_to_enter(&self.repositories, actor, request.card_id).await?;
        let category = self
            .repositories
            .categories
            .find(company_id, request.category_id)
            .await?
            .filter(|category| !category.is_payroll() || sees_payroll(actor))
            .ok_or(UseCaseError::NotFound("category"))?;
        CashDirection::Out.check_category(category.kind())?;
        if request.occurred_on < card.controlled_from() {
            return Err(before_start(&card));
        }
        check_not_future(request.occurred_on, "occurred_on")?;
        let transaction = Transaction::new(TransactionDraft {
            company_id,
            account_id: card.account_id(),
            direction: CashDirection::Out,
            amount: request.amount,
            occurred_on: request.occurred_on,
            description: &request.description,
            origin: TransactionOrigin::Manual(category.id()),
        })?;
        let entry = CardEntry::charge(
            &card,
            transaction.id(),
            request.occurred_on,
            transaction.amount(),
        );
        let id = entry.id;

        let action = ActionPerformed::new(actor, "finance.card_entry.charge", "card_entry", id)
            .after(json!({
                "entry": entry_json(&entry),
                "transaction": transaction_json(&transaction),
            }))
            .personal_fields(["/transaction/description"]);
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), id));
        changes.periods.extend(bill_touches(&card, &entry));
        changes.credit.locks.push(lock);
        changes.credit.bills = bills_of(&card, entry.installments.iter().map(|part| part.month));
        changes.credit.entries.push(Stored::New(entry));
        changes.transactions.push(Stored::New(transaction));
        period_lock::commit(&self.repositories, changes).await?;
        Ok(id)
    }
}
