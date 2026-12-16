pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::conflict;
use crate::enterprise::entities::discount_alias::DiscountAlias;

pub const MANUAL_DISCOUNT_KIND_WRITE: &str = "discount_alias:update";
const READ_PERMISSIONS: [&str; 3] = ["manual_ticket:create", "ticket:read", "discount_alias:read"];
const NAME_IN_USE: &str = "manual_discount_kind_name_in_use";
const NAME_IN_USE_MESSAGE: &str = "Já existe um tipo de desconto com este nome.";
const KIND_IN_USE: &str = "manual_discount_kind_in_use";
const KIND_IN_USE_MESSAGE: &str = "Este tipo de desconto está em tickets e não pode ser removido.";

fn require_read(actor: &Actor) -> Result<(), UseCaseError> {
    if !READ_PERMISSIONS
        .iter()
        .any(|permission| actor.has(permission))
    {
        return Err(UseCaseError::Forbidden("discount_alias:read"));
    }
    actor
        .user_id()
        .map(|_| ())
        .ok_or(UseCaseError::Forbidden("user"))
}

fn require_write(actor: &Actor) -> Result<Uuid, UseCaseError> {
    actor.require(MANUAL_DISCOUNT_KIND_WRITE)?;
    actor.user_id().ok_or(UseCaseError::Forbidden("user"))
}

fn name_in_use() -> UseCaseError {
    conflict(NAME_IN_USE, NAME_IN_USE_MESSAGE)
}

fn kind_json(kind: &DiscountAlias) -> Value {
    json!({
        "id": kind.id(),
        "company_id": kind.company_id(),
        "name": kind.name(),
        "moisture": kind.moisture(),
        "unit": kind.unit(),
        "created_at": kind.created_at(),
    })
}

#[cfg(test)]
pub(crate) async fn test_kind(
    store: &std::sync::Arc<crate::application::repositories::fakes::store::FakeStore>,
    actor: &Actor,
    name: &str,
    moisture: bool,
) -> DiscountAlias {
    register::RegisterManualDiscountKindUseCase::new(store.clone())
        .handle(
            actor,
            register::RegisterManualDiscountKindRequest {
                name: name.to_string(),
                moisture,
                unit: None,
            },
        )
        .await
        .unwrap()
        .data
}

#[cfg(test)]
mod tests;
