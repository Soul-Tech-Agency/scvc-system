pub mod list;
pub mod register;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::UseCaseError;

use crate::enterprise::entities::machine::Machine;

fn machine_state(machine: &Machine) -> Value {
    json!({
        "name": machine.name(),
        "kind": machine.kind().as_str(),
        "identification": machine.identification(),
        "active": machine.is_active(),
    })
}

fn name_in_use() -> UseCaseError {
    UseCaseError::Conflict {
        code: "machine_name_in_use",
        message: "Já existe uma máquina com este nome.".to_string(),
    }
}
