pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::transaction_repository::TransactionEntry;
use crate::application::usecases::contract_advance::sees_advances;
use crate::application::usecases::document::PAYROLL_LINE;
use crate::application::usecases::intercompany::hidden_payroll;
use crate::application::usecases::{LabelIds, Repositories};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub fn transaction_json(transaction: &Transaction) -> serde_json::Value {
    json!({
        "id": transaction.id(),
        "company_id": transaction.company_id(),
        "account_id": transaction.account_id(),
        "direction": transaction.direction().as_str(),
        "amount": transaction.amount(),
        "occurred_on": transaction.occurred_on(),
        "description": transaction.description(),
        "origin": transaction.origin().as_str(),
        "origin_id": transaction.origin().origin_id(),
        "category_id": transaction.origin().category_id(),
        "planting_id": transaction.planting_id(),
        "created_at": transaction.created_at(),
        "deleted_at": transaction.deleted_at(),
    })
}

/// The movements of a payroll payment between companies, and of the settlements of its bills, as
/// who can't see the payroll reads them, and every one that shows a person's pay, as who can't see
/// it does.
async fn hide_payroll(
    repositories: &Repositories,
    actor: &Actor,
    entries: &mut [TransactionEntry],
) -> Result<(), UseCaseError> {
    let ids: Vec<Uuid> = entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.transaction.origin(),
                TransactionOrigin::Intercompany(_) | TransactionOrigin::Settlement(_)
            )
        })
        .map(|entry| entry.transaction.id())
        .collect();
    let hidden = hidden_payroll(repositories.sharing.as_ref(), actor, &ids).await?;
    for entry in entries {
        if entry.payroll_hidden || hidden.contains(&entry.transaction.id()) {
            entry.transaction.describe(PAYROLL_LINE)?;
        }
    }
    Ok(())
}

/// Which contract an entry is the advance of, only for who sees the advances.
fn hide_advances(actor: &Actor, entries: &mut [TransactionEntry]) {
    if !sees_advances(actor) {
        for entry in entries {
            entry.advance = None;
        }
    }
}

pub fn label_ids<'a>(entries: impl Iterator<Item = &'a TransactionEntry>) -> LabelIds {
    let mut ids = LabelIds::default();
    for entry in entries {
        ids.accounts.push(entry.transaction.account_id());
        ids.transaction_cards.push(entry.transaction.id());
        ids.accounts.extend(entry.counterpart_account_id);
        ids.categories.extend(entry.category_id);
        ids.plantings.extend(entry.transaction.planting_id());
        if let TransactionOrigin::Intercompany(payment_id) = entry.transaction.origin() {
            ids.intercompany_payments.push(payment_id);
        }
    }
    ids
}
