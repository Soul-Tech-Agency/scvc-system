pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;

use crate::application::repositories::traits::transaction_repository::TransactionEntry;
use crate::application::usecases::LabelIds;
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
