pub mod list;
pub mod remove;
pub mod set;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{closed_months_of, rule, subjects};
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::repositories::traits::work_schedule_repository::{
    ExpectedHoursRead, WorkScheduleRepository,
};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::work_schedule::WorkSchedule;
use crate::enterprise::value_objects::employment_kind::EmploymentKind;
use crate::enterprise::value_objects::expected_hours::ExpectedHours;
use crate::enterprise::value_objects::month::months_text;

pub(super) async fn read_for_change(
    actor: &Actor,
    employees: &dyn EmployeeRepository,
    schedules: &dyn WorkScheduleRepository,
    absences: &dyn AbsenceRepository,
    closings: &dyn TimeSheetClosingRepository,
    employee_id: Uuid,
) -> Result<(Employee, ExpectedHoursRead), UseCaseError> {
    let company_id = actor.company_id();
    let employee = employees
        .find_by_id(company_id, employee_id)
        .await?
        .ok_or(UseCaseError::NotFound("employee"))?;
    let employee_version = employee.version();
    let schedules = schedules.of_employees(company_id, &[employee_id]).await?;
    let absences = absences.of_employees(company_id, &[employee_id]).await?;
    let closed_months = closed_months_of(closings, company_id, &[employee_id])
        .await?
        .remove(&employee_id)
        .unwrap_or_default()
        .months();
    Ok((
        employee,
        ExpectedHoursRead {
            employee_version,
            schedules,
            absences,
            closed_months,
        },
    ))
}

pub(super) fn only_registered(employee: &Employee) -> Result<(), UseCaseError> {
    if employee.kind() == EmploymentKind::Registered {
        return Ok(());
    }
    Err(rule(
        "only_registered",
        "Só funcionário registrado tem horário previsto e ausências.",
    ))
}

/// `seen`, when it was said: the `saved_at` of the day's schedule as it was read, or that there
/// was none. Nobody replaces or removes what he had not read.
fn only_what_was_seen(
    stored: Option<&WorkSchedule>,
    seen: Option<Option<DateTime<Utc>>>,
) -> Result<(), UseCaseError> {
    match seen {
        Some(seen) if seen != stored.map(WorkSchedule::saved_at) => {
            Err(RepositoryError::Conflict("staff.work_schedules".to_string()).into())
        }
        _ => Ok(()),
    }
}

/// A closed month keeps its numbers: refuses `after` when one of them would expect something
/// else.
fn keep_closed_months(
    employee: &Employee,
    read: &ExpectedHoursRead,
    after: Vec<WorkSchedule>,
) -> Result<(), UseCaseError> {
    let before = ExpectedHours::new(employee, read.schedules.clone(), &read.absences);
    let after = ExpectedHours::new(employee, after, &read.absences);
    let changed = before.changed_months(&after, &read.closed_months);
    let last = read.closed_months.iter().max();
    let Some(last) = last.filter(|_| !changed.is_empty()) else {
        return Ok(());
    };
    let (these, the) = if changed.len() == 1 {
        ("esse mês", "o mês")
    } else {
        ("esses meses", "os meses")
    };
    Err(rule(
        "month_closed",
        &format!(
            "O ponto de {} já está fechado, e este horário mudaria {these}. \
             Comece em {} ou peça ao dono para reabrir {the}.",
            months_text(&changed),
            last.next().first_day().format("%d/%m/%Y")
        ),
    ))
}

fn schedule_json(schedule: &WorkSchedule) -> Value {
    json!({
        "employee_id": schedule.employee_id(),
        "starts_on": schedule.starts_on(),
        "minutes": schedule.minutes(),
    })
}

fn schedule_action(actor: &Actor, name: &str, employee: &Employee) -> ActionPerformed {
    ActionPerformed::new(actor, name, "employee", employee.id())
        .personal_fields(["/starts_on", "/minutes"])
        .read_permission("time_punch:read")
        .subject_ids(subjects(employee))
}
