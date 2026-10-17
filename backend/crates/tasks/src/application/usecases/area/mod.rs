pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;

use crate::enterprise::entities::area::Area;

fn area_state(area: &Area) -> Value {
    json!({
        "name": area.name(),
        "deleted_at": area.deleted_at(),
    })
}

fn name_in_use() -> UseCaseError {
    UseCaseError::Conflict {
        code: "area_name_in_use",
        message: "Já existe uma área com este nome.".to_string(),
    }
}
