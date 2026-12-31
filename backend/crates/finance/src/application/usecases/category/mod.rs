pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod report;
pub mod update;

use serde_json::json;
use shared_kernel::Actor;

use crate::application::usecases::hides_pay;
use crate::enterprise::entities::category::Category;

pub const NAME_IN_USE: &str = "Já existe uma categoria com este nome nesta companhia.";

/// Who may not see each person's pay reads the payroll categories only to register a payment to an
/// employee (#158).
fn hides_payroll(actor: &Actor) -> bool {
    hides_pay(actor) && !actor.has("employee_payment:create")
}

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
