pub mod get;
pub mod update;

use serde_json::{Value, json};

use crate::enterprise::entities::drying_cost_items::DryingCostItems;

fn items_json(items: &DryingCostItems) -> Value {
    json!({
        "items": items
            .items()
            .iter()
            .map(|item| json!({ "category_id": item.category_id, "share": item.share }))
            .collect::<Vec<_>>(),
    })
}
