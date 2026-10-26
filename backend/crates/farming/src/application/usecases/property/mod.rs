pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;

use crate::enterprise::entities::property::Property;

fn property_state(property: &Property) -> Value {
    json!({
        "name": property.name(),
        "deleted_at": property.deleted_at(),
    })
}

fn name_in_use() -> UseCaseError {
    UseCaseError::Conflict {
        code: "property_name_in_use",
        message: "Já existe uma propriedade com este nome.".to_string(),
    }
}
