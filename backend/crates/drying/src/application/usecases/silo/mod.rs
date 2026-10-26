pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::SiloRepository;
use crate::enterprise::entities::silo::Silo;

fn silo_state(silo: &Silo) -> Value {
    json!({
        "name": silo.name(),
        "deleted_at": silo.deleted_at(),
    })
}

fn name_in_use() -> UseCaseError {
    UseCaseError::Conflict {
        code: "silo_name_in_use",
        message: "Já existe um silo com este nome.".to_string(),
    }
}

fn in_use() -> UseCaseError {
    DomainError::Rule {
        code: "silo_in_use",
        message: "O silo já está em leituras e não pode ser apagado.".to_string(),
    }
    .into()
}

async fn active(
    repository: &dyn SiloRepository,
    company_id: Uuid,
    id: Uuid,
) -> Result<Silo, UseCaseError> {
    repository
        .find(company_id, id)
        .await?
        .filter(|silo| !silo.is_removed())
        .ok_or(UseCaseError::NotFound("silo"))
}
