use chrono::{NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::charge::CardEntryResponse;
use super::{
    before_start, bill_touches, bills_of, card_to_enter, entry_json, over_purchase, shown,
};
use crate::application::repositories::traits::credit_card_repository::{
    REFUND_OVER_PURCHASE, RefundChange,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::document::sees_payroll;
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{Repositories, attempt_of, invalid, period_lock};
use crate::enterprise::entities::credit_card::{CardEntry, ExpenseRefund, RefundOrigin};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::calendar::check_not_future;
use crate::enterprise::value_objects::card_entry_kind::CardEntryKind;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::text::{MAX_LENGTH, shortened};
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct RegisterRefundRequest {
    pub card_id: Uuid,
    pub amount: i64,
    pub refunded_on: NaiveDate,
    /// The purchase or the charge refunded.
    pub entry_id: Option<Uuid>,
    /// Without a purchase in the system: the expense category it lowers.
    pub category_id: Option<Uuid>,
    pub retry: RequestKey,
}

/// What the refund lowers.
struct Refunded {
    origin: RefundOrigin,
    entry_id: Option<Uuid>,
    description: String,
}

pub struct RegisterRefundUseCase {
    repositories: Repositories,
}

/// A short copy of the expense's description. A payroll expense isn't named: who
/// reads the transactions may not see the payroll.
fn described(payroll: bool, named: &str) -> String {
    if payroll {
        return "Reembolso no cartão".to_string();
    }
    shortened(&format!("Reembolso: {named}"), MAX_LENGTH)
}

impl RegisterRefundUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    /// A credit in the bill of its date that lowers an expense on that date (ADR 0053 D8). It is
    /// no income, and the title paid stays paid.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterRefundRequest,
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
        request: &RegisterRefundRequest,
        attempt: Option<&Attempt>,
    ) -> Result<Uuid, UseCaseError> {
        capped_money("amount", request.amount)?;
        let company_id = actor.company_id();
        self.check_payroll(actor, request).await?;
        let (lock, card) = card_to_enter(&self.repositories, actor, request.card_id).await?;
        let refunded = self.refunded(actor, request).await?;
        if request.refunded_on < card.controlled_from() {
            return Err(before_start(&card));
        }
        check_not_future(request.refunded_on, "refunded_on")?;

        let refund_id = Uuid::now_v7();
        let transaction = Transaction::new(TransactionDraft {
            company_id,
            account_id: card.account_id(),
            direction: CashDirection::In,
            amount: request.amount,
            occurred_on: request.refunded_on,
            description: &refunded.description,
            origin: TransactionOrigin::CardRefund(refund_id),
        })?;
        let entry = CardEntry::credit(
            &card,
            transaction.id(),
            request.refunded_on,
            transaction.amount(),
        );
        let refund = ExpenseRefund {
            id: refund_id,
            company_id,
            origin: refunded.origin,
            amount: request.amount,
            refunded_on: request.refunded_on,
            created_at: Utc::now(),
        };
        let id = entry.id;

        let action = ActionPerformed::new(actor, "finance.card_entry.refund", "card_entry", id)
            .after(json!({
                "entry": entry_json(&entry),
                "transaction": transaction_json(&transaction),
                "refunded_entry_id": refunded.entry_id,
                "refunds": { "origin": refund.origin.as_str(), "origin_id": refund.origin.id() },
            }))
            .personal_fields(["/transaction/description"]);
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), id));
        changes.periods.extend(bill_touches(&card, &entry));
        changes.credit.locks.push(lock);
        changes.credit.bills = bills_of(&card, entry.installments.iter().map(|part| part.month));
        changes.credit.entries.push(Stored::New(entry));
        changes.credit.refunds.push(RefundChange::New {
            refund,
            entry_id: refunded.entry_id,
        });
        changes.transactions.push(Stored::New(transaction));
        period_lock::commit(&self.repositories, changes)
            .await
            .map_err(|error| match &error {
                UseCaseError::Repository(RepositoryError::Conflict(code))
                    if code == REFUND_OVER_PURCHASE =>
                {
                    over_purchase()
                }
                _ => error,
            })?;
        Ok(id)
    }

    /// Before any other answer, which could tell the amount or the card of a payroll expense.
    async fn check_payroll(
        &self,
        actor: &Actor,
        request: &RegisterRefundRequest,
    ) -> Result<(), UseCaseError> {
        let Some(entry_id) = request.entry_id.filter(|_| !sees_payroll(actor)) else {
            return Ok(());
        };
        let view = self
            .repositories
            .credit_cards
            .entry(actor.company_id(), entry_id)
            .await?;
        if view.is_some_and(|view| view.payroll) {
            return Err(UseCaseError::NotFound("card_entry"));
        }
        Ok(())
    }

    async fn refunded(
        &self,
        actor: &Actor,
        request: &RegisterRefundRequest,
    ) -> Result<Refunded, UseCaseError> {
        let company_id = actor.company_id();
        match (request.entry_id, request.category_id) {
            (Some(entry_id), None) => {
                let view = self
                    .repositories
                    .credit_cards
                    .entry(company_id, entry_id)
                    .await?
                    .filter(|view| view.entry.card_id == request.card_id)
                    .ok_or(UseCaseError::NotFound("card_entry"))?;
                let origin = match (view.entry.kind, view.origin, view.entry.transaction_id) {
                    (CardEntryKind::Purchase, Some(TransactionOrigin::Settlement(id)), _) => {
                        RefundOrigin::Settlement(id)
                    }
                    (
                        CardEntryKind::Purchase | CardEntryKind::Charge,
                        Some(TransactionOrigin::Manual(_)),
                        Some(id),
                    ) => RefundOrigin::Transaction(id),
                    _ => return Err(UseCaseError::NotFound("card_entry")),
                };
                if view.occurred_on.is_some_and(|on| request.refunded_on < on) {
                    return Err(invalid(
                        "refunded_on",
                        "A data do reembolso não pode ser anterior à compra.",
                    ));
                }
                if request.amount > view.amount() - view.refunded {
                    return Err(over_purchase());
                }
                Ok(Refunded {
                    origin,
                    entry_id: Some(entry_id),
                    description: described(view.payroll, &view.description.unwrap_or_default()),
                })
            }
            (None, Some(category_id)) => {
                let category = self
                    .repositories
                    .categories
                    .find(company_id, category_id)
                    .await?
                    .filter(|category| !category.is_payroll() || sees_payroll(actor))
                    .ok_or(UseCaseError::NotFound("category"))?;
                CashDirection::Out.check_category(category.kind())?;
                Ok(Refunded {
                    origin: RefundOrigin::Category(category.id()),
                    entry_id: None,
                    description: described(category.is_payroll(), category.name()),
                })
            }
            _ => Err(invalid(
                "entry_id",
                "Escolha a compra reembolsada ou, sem ela, uma categoria.",
            )),
        }
    }
}
