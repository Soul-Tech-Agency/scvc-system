pub mod get;
pub mod list;
pub mod register;

use shared_kernel::Actor;

use crate::enterprise::entities::change_record::ChangeRecord;

const ASSISTANT_HIDDEN_PREFIXES: &[&str] = &["partner_contract:"];
/// The actions whose `before` and `after` are a movement.
pub const MOVEMENT_ACTIONS: &str = "inventory.movement.";

fn hidden_from_assistant(actor: &Actor, permission: &str) -> bool {
    actor.caller().assistant_connection_id().is_some()
        && ASSISTANT_HIDDEN_PREFIXES
            .iter()
            .any(|prefix| permission.starts_with(prefix))
}

fn readable_by(actor: &Actor, mut record: ChangeRecord) -> ChangeRecord {
    if record.read_permission().is_some_and(|permission| {
        !actor.has(permission) || hidden_from_assistant(actor, permission)
    }) {
        record.restrict();
    }
    if record.action().starts_with(MOVEMENT_ACTIONS) {
        record.restrict_other_companies_lines();
    }
    record
}
