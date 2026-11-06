pub mod list;
pub mod register;
pub mod update;

use serde_json::{Value, json};

use crate::enterprise::entities::revenue_code::RevenueCode;

pub fn code_json(code: &RevenueCode) -> Value {
    json!({
        "id": code.id(),
        "code": code.code(),
        "description": code.description(),
        "component": code.component().as_str(),
    })
}
