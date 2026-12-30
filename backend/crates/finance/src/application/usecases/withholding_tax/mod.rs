pub mod get;
pub mod list;
pub mod notices;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;

use crate::application::usecases::LabelIds;
use crate::enterprise::entities::withholding_tax::WithholdingTax;

pub const NAME_IN_USE: &str = "Já existe um imposto com este nome nesta companhia.";

pub fn withholding_tax_json(tax: &WithholdingTax) -> serde_json::Value {
    json!({
        "id": tax.id(),
        "company_id": tax.company_id(),
        "name": tax.name(),
        "rate": tax.rate().hundredths(),
        "withheld_by_default": tax.withheld_by_default(),
        "active": tax.is_active(),
        "payee_id": tax.payee_id(),
        "due_day": tax.due_day(),
        "due_day_adjustment": tax.due_day_adjustment().as_str(),
        "created_at": tax.created_at(),
        "deleted_at": tax.deleted_at(),
    })
}

pub fn label_ids<'a>(taxes: impl Iterator<Item = &'a WithholdingTax>) -> LabelIds {
    LabelIds {
        partners: taxes.map(WithholdingTax::payee_id).collect(),
        ..LabelIds::default()
    }
}
