pub(crate) mod costs;
pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod purge;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod update;

use serde_json::{Value, json};

use crate::enterprise::entities::Harvest;

fn snapshot(harvest: &Harvest) -> Value {
    json!({
        "id": harvest.id(),
        "name": harvest.name(),
        "crop": harvest.crop().as_str(),
        "starts_on": harvest.starts_on(),
        "ends_on": harvest.ends_on(),
        "created_at": harvest.created_at(),
        "deleted_at": harvest.deleted_at(),
    })
}
