pub mod get;
pub mod list;
pub mod register;

use shared_kernel::Actor;

use crate::enterprise::entities::change_record::ChangeRecord;

const ASSISTANT_HIDDEN_PREFIXES: &[&str] = &["partner_contract:"];
/// The actions about an employee's absence, which may hint at his health.
const ABSENCE_ACTIONS: &str = "staff.employee.absence_";

fn hidden_from_assistant(actor: &Actor, permission: &str) -> bool {
    actor.caller().assistant_connection_id().is_some()
        && ASSISTANT_HIDDEN_PREFIXES
            .iter()
            .any(|prefix| permission.starts_with(prefix))
}

fn hidden_from_a_key(actor: &Actor, action: &str) -> bool {
    actor.user_id().is_none() && action.starts_with(ABSENCE_ACTIONS)
}

fn readable_by(actor: &Actor, mut record: ChangeRecord) -> ChangeRecord {
    if record.read_permission().is_some_and(|permission| {
        !actor.has(permission)
            || hidden_from_assistant(actor, permission)
            || hidden_from_a_key(actor, record.action())
    }) {
        record.restrict();
    }
    record
}
