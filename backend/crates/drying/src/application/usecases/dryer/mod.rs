pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::DryerRepository;
use crate::enterprise::entities::dryer::Dryer;

fn dryer_state(dryer: &Dryer) -> Value {
    json!({
        "name": dryer.name(),
        "temperature_names": dryer.temperature_names(),
        "deleted_at": dryer.deleted_at(),
    })
}

fn name_in_use() -> UseCaseError {
    UseCaseError::Conflict {
        code: "dryer_name_in_use",
        message: "Já existe um secador com este nome.".to_string(),
    }
}

fn in_use() -> UseCaseError {
    DomainError::Rule {
        code: "dryer_in_use",
        message: "O secador já tem turnos e não pode ser apagado.".to_string(),
    }
    .into()
}

async fn active(
    repository: &dyn DryerRepository,
    company_id: Uuid,
    id: Uuid,
) -> Result<Dryer, UseCaseError> {
    repository
        .find(company_id, id)
        .await?
        .filter(|dryer| !dryer.is_removed())
        .ok_or(UseCaseError::NotFound("dryer"))
}
