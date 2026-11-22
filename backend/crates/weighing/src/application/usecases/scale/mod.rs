pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod purge;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod update;

use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::ScaleRepository;
use crate::enterprise::entities::Scale;
use crate::enterprise::value_objects::rules;

pub(crate) fn snapshot(scale: &Scale) -> Value {
    json!({
        "name": scale.name(),
        "responsible_user_id": scale.responsible_user_id(),
        "deleted_at": scale.deleted_at(),
    })
}

pub(crate) async fn check_responsible(
    memberships: &Arc<dyn MembershipDirectory>,
    company_id: Uuid,
    user_id: Uuid,
) -> Result<(), UseCaseError> {
    if memberships
        .allows(company_id, user_id, "ticket:read")
        .await?
    {
        Ok(())
    } else {
        Err(rules::invalid_responsible().into())
    }
}

pub(crate) async fn find(
    repository: &Arc<dyn ScaleRepository>,
    actor: &Actor,
    id: Uuid,
) -> Result<Scale, UseCaseError> {
    repository
        .find_by_id(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("scale"))
}
