pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod unlink_partner;
pub(crate) mod update;

use serde_json::{Value, json};

use crate::enterprise::entities::ParticipantAlias;

pub(crate) fn snapshot(alias: &ParticipantAlias) -> Value {
    json!({
        "scale_id": alias.scale_id(),
        "partner_type": alias.partner_type().as_str(),
        "external_id": alias.external_id(),
        "name": alias.name(),
        "partner_id": alias.partner_id(),
        "own_stock": alias.own_stock(),
    })
}
