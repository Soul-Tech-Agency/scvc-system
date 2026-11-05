pub mod list;
pub mod set;

use serde_json::{Value, json};

use crate::enterprise::entities::provision_opening::ProvisionOpening;

pub fn opening_json(opening: &ProvisionOpening) -> Value {
    json!({
        "id": opening.id(),
        "employee_id": opening.employee_id(),
        "kind": opening.kind().as_str(),
        "as_of": opening.as_of().first_day(),
        "amount": opening.amount(),
        "document_id": opening.document_id(),
    })
}
