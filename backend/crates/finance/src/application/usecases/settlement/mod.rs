pub mod get;
pub mod list;
pub mod register;
pub mod remove;

use serde_json::json;

use crate::application::usecases::LabelIds;
use crate::enterprise::entities::settlement::Settlement;

pub fn settlement_json(settlement: &Settlement) -> serde_json::Value {
    json!({
        "id": settlement.id(),
        "company_id": settlement.company_id(),
        "title_id": settlement.title_id(),
        "installment_number": settlement.installment_number(),
        "account_id": settlement.account_id(),
        "amount": settlement.amount(),
        "interest": settlement.interest(),
        "discount": settlement.discount(),
        "settled_on": settlement.settled_on(),
        "created_at": settlement.created_at(),
        "deleted_at": settlement.deleted_at(),
    })
}

pub fn label_ids<'a>(settlements: impl Iterator<Item = &'a Settlement>) -> LabelIds {
    LabelIds {
        accounts: settlements.map(Settlement::account_id).collect(),
        ..LabelIds::default()
    }
}
