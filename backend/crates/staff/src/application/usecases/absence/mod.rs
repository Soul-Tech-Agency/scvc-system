pub mod register;
pub mod remove;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::subjects;
use super::time_punch::month_closed;
use crate::application::repositories::traits::work_schedule_repository::ExpectedHoursRead;
use crate::enterprise::entities::absence::Absence;
use crate::enterprise::entities::employee::Employee;

/// The days of a closed month gain and lose no absence.
fn keep_closed_months(absence: &Absence, read: &ExpectedHoursRead) -> Result<(), UseCaseError> {
    if read
        .closed_months
        .iter()
        .any(|month| absence.touches(*month))
    {
        return Err(month_closed());
    }
    Ok(())
}

fn absence_json(absence: &Absence) -> Value {
    json!({
        "absence_id": absence.id(),
        "employee_id": absence.employee_id(),
        "kind": absence.kind().as_str(),
        "starts_on": absence.starts_on(),
        "ends_on": absence.ends_on(),
    })
}

fn absence_action(actor: &Actor, name: &str, employee: &Employee) -> ActionPerformed {
    ActionPerformed::new(actor, name, "employee", employee.id())
        .personal_fields(["/kind", "/starts_on", "/ends_on"])
        .read_permission("time_punch:read")
        .subject_ids(subjects(employee))
}
