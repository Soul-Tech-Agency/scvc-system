use serde::Serialize;
use utoipa::ToSchema;

use crate::enterprise::value_objects::actor_kind::ActorKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActorKindData {
    User,
    Integration,
    System,
    Anonymous,
}

impl From<ActorKind> for ActorKindData {
    fn from(kind: ActorKind) -> Self {
        match kind {
            ActorKind::User => ActorKindData::User,
            ActorKind::Integration => ActorKindData::Integration,
            ActorKind::System => ActorKindData::System,
            ActorKind::Anonymous => ActorKindData::Anonymous,
        }
    }
}
