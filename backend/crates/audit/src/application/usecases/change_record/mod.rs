pub mod get;
pub mod list;
pub mod register;

use shared_kernel::Actor;

use crate::enterprise::entities::change_record::ChangeRecord;

fn readable_by(actor: &Actor, mut record: ChangeRecord) -> ChangeRecord {
    if record
        .read_permission()
        .is_some_and(|permission| !actor.has(permission))
    {
        record.restrict();
    }
    record
}
