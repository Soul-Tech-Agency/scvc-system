pub mod get;
pub mod update;

use serde_json::json;
use uuid::Uuid;

use crate::application::repositories::traits::withholding_tax_repository::ProducerTax;

pub fn settings_json(producer_id: Uuid, taxes: &[ProducerTax]) -> serde_json::Value {
    json!({
        "producer_id": producer_id,
        "settings": taxes
            .iter()
            .filter_map(|producer_tax| {
                producer_tax.setting.map(|withheld| json!({
                    "tax_id": producer_tax.tax.id(),
                    "withheld": withheld,
                }))
            })
            .collect::<Vec<_>>(),
    })
}
