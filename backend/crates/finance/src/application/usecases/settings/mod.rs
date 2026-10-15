pub mod get;
pub mod update;

use serde_json::json;

use crate::enterprise::entities::settings::Settings;

pub fn settings_json(settings: &Settings) -> serde_json::Value {
    json!({
        "company_id": settings.company_id(),
        "withdrawal_markup_per_sack": settings.withdrawal_markup_per_sack(),
        "drying_cleaning_fee_per_sack": settings.drying_cleaning_fee_per_sack(),
    })
}
