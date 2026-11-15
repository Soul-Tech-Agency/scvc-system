pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};

use crate::application::usecases::{conflict, map_conflict};
use crate::enterprise::entities::cost_center::CostCenter;
use shared_kernel::{RepositoryError, UseCaseError};

pub fn cost_center_json(cost_center: &CostCenter) -> Value {
    json!({
        "id": cost_center.id(),
        "kind": cost_center.kind().as_str(),
        "name": cost_center.name().as_str(),
        "field_id": cost_center.field_id(),
        "system_key": cost_center.system_key().map(|key| key.as_str()),
    })
}

pub fn name_taken(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(constraint) if constraint == "cost_centers_field_key" => {
            conflict("cost_center_exists", "Este talhão já é um centro de custo.")
        }
        other => map_conflict(other, "cost_centers_name_key", || {
            conflict(
                "cost_center_exists",
                "Já existe um centro de custo com esse nome.",
            )
        }),
    }
}
