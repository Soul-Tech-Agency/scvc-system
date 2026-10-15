pub mod get;
pub mod list;
pub mod register;
pub mod remove;

use serde_json::json;

use crate::application::usecases::LabelIds;
use crate::enterprise::entities::board_price::BoardPrice;

pub fn board_price_json(entry: &BoardPrice) -> serde_json::Value {
    json!({
        "id": entry.id(),
        "company_id": entry.company_id(),
        "product_id": entry.product_id(),
        "effective_at": entry.effective_at(),
        "price_per_sack": entry.price_per_sack(),
        "created_at": entry.created_at(),
    })
}

pub fn label_ids<'a>(entries: impl Iterator<Item = &'a BoardPrice>) -> LabelIds {
    LabelIds {
        products: entries.map(BoardPrice::product_id).collect(),
        ..LabelIds::default()
    }
}
