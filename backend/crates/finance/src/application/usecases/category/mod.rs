pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod report;
pub mod update;

use serde_json::json;

use crate::enterprise::entities::category::Category;

pub const NAME_IN_USE: &str = "Já existe uma categoria com este nome nesta companhia.";

pub fn category_json(category: &Category) -> serde_json::Value {
    json!({
        "id": category.id(),
        "company_id": category.company_id(),
        "name": category.name(),
        "kind": category.kind().as_str(),
        "system_key": category.system_key().map(|key| key.as_str()),
        "is_payroll": category.is_payroll(),
        "created_at": category.created_at(),
        "deleted_at": category.deleted_at(),
    })
}
