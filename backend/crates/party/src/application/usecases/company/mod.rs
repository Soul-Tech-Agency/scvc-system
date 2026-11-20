pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod update;

use serde_json::{Value, json};

use crate::application::usecases::member::snapshot as member_snapshot;
use crate::enterprise::entities::Company;

pub(crate) const PERSONAL_FIELDS: [&str; 1] = ["/document"];

pub(crate) fn snapshot(company: &Company) -> Value {
    json!({
        "id": company.id(),
        "name": company.name(),
        "document": company.document().as_str(),
        "kind": company.kind().as_str(),
        "created_at": company.created_at(),
        "deleted_at": company.deleted_at(),
    })
}

pub(crate) fn snapshot_with_members(company: &Company) -> Value {
    let mut value = snapshot(company);
    value["members"] = company.members().iter().map(member_snapshot).collect();
    value
}
