use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{bill_touches, card_of_entry, check_not_refunded, check_unpaid, entry_json};
use crate::application::repositories::traits::credit_card_repository::RefundChange;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::document::sees_payroll;
use crate::application::usecases::intercompany::transaction_from_payment;
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{Repositories, period_lock};
use crate::enterprise::value_objects::card_entry_kind::CardEntryKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const OF_MONEY: &str = "transaction:delete";
const OF_THE_REST: &str = "settlement:update";

pub struct RemoveCardEntryRequest {
    pub id: Uuid,
}

pub struct RemoveCardEntryUseCase {
    repositories: Repositories,
}

impl RemoveCardEntryUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    /// Reverses a charge, a refund, a lançamento, or the rest of a bill with all its parts. What
    /// pays or receives a title is reversed by its settlement, and what was owed at the start
    /// never is.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveCardEntryRequest,
    ) -> Result<(), UseCaseError> {
        if !actor.has(OF_THE_REST) {
            actor.require(OF_MONEY)?;
        }

        let company_id = actor.company_id();
        let view = self
            .repositories
            .credit_cards
            .entry(company_id, request.id)
            .await?
            .filter(|view| !view.payroll || sees_payroll(actor))
            .ok_or(UseCaseError::NotFound("card_entry"))?;
        if matches!(view.origin, Some(TransactionOrigin::Intercompany(_))) {
            return Err(transaction_from_payment());
        }
        match view.entry.kind {
            CardEntryKind::Carry => actor.require(OF_THE_REST)?,
            CardEntryKind::Opening => return Err(UseCaseError::NotFound("card_entry")),
            CardEntryKind::Purchase | CardEntryKind::Charge | CardEntryKind::Credit => {
                if !matches!(
                    view.origin,
                    Some(TransactionOrigin::Manual(_) | TransactionOrigin::CardRefund(_))
                ) {
                    return Err(UseCaseError::NotFound("card_entry"));
                }
                actor.require(OF_MONEY)?;
            }
        }
        check_not_refunded(&view)?;
        check_unpaid(&self.repositories, &view.entry).await?;
        let (lock, card) =
            card_of_entry(&self.repositories, company_id, view.entry.card_id).await?;

        let mut entry = view.entry;
        let before = entry_json(&entry);
        entry.reverse();
        let mut changes = Changes::default();
        let mut removed = None;
        if let Some(id) = entry.transaction_id {
            let mut transaction = self
                .repositories
                .transactions
                .find(company_id, id)
                .await?
                .ok_or(UseCaseError::NotFound("transaction"))?;
            removed = Some(transaction_json(&transaction));
            transaction.remove();
            changes.transactions.push(Stored::Changed(transaction));
        }
        if let (Some(TransactionOrigin::CardRefund(id)), Some(reversed_at)) =
            (view.origin, entry.reversed_at)
        {
            changes.credit.refunds.push(RefundChange::Reversed {
                id,
                company_id,
                reversed_at,
            });
        }
        changes.actions.push(
            ActionPerformed::new(actor, "finance.card_entry.reverse", "card_entry", entry.id)
                .before(json!({ "entry": before, "transaction": removed }))
                .after(json!({ "reversed_at": entry.reversed_at }))
                .personal_fields(["/transaction/description"]),
        );
        changes.periods.extend(bill_touches(&card, &entry));
        changes.credit.locks.push(lock);
        changes.credit.entries.push(Stored::Changed(entry));
        period_lock::commit(&self.repositories, changes).await?;
        Ok(())
    }
}
