//! Who reaches the salary (ADR 0015, Decision 7 and amendment `f6ce8bba`).
//!
//! The only place that decides it: `staff` checks `finance`'s permissions here and
//! nowhere else. If the user decides that `employee_payment:read` alone lets a manager
//! write the salary, only `WRITE` changes.

use shared_kernel::{Actor, UseCaseError};

pub const PAYMENT_READ: &str = crate::enterprise::value_objects::salary::SALARY_READ_PERMISSION;
pub const PAYMENT_CREATE: &str = "employee_payment:create";

/// Seeing the salary fields, the preview and the launched months.
pub const READ: [&str; 1] = [PAYMENT_READ];
/// Registering a Registrado or PJ, or setting or changing the salary: the system then
/// registers payments and payables month after month, as finance's `register` does.
pub const WRITE: [&str; 2] = [PAYMENT_READ, PAYMENT_CREATE];

/// `finance` permissions `staff` checks; `app`'s catalog test (S4) asserts they exist.
pub const FINANCE_PERMISSIONS: [&str; 2] = WRITE;

fn require_all(actor: &Actor, permissions: &[&'static str]) -> Result<(), UseCaseError> {
    permissions
        .iter()
        .try_for_each(|permission| actor.require(permission))
}

pub fn can_read(actor: &Actor) -> bool {
    READ.iter().all(|permission| actor.has(permission))
}

pub fn require_read(actor: &Actor) -> Result<(), UseCaseError> {
    require_all(actor, &READ)
}

pub fn require_write(actor: &Actor) -> Result<(), UseCaseError> {
    require_all(actor, &WRITE)
}

/// An employee change that makes the system launch salary months again from terms set
/// earlier: undoing a termination or moving it later, or changing the admission
/// (Sec L-1). On an employee with a salary it is a salary write.
pub struct ScheduleChange {
    pub has_salary: bool,
    pub admission_changed: bool,
    pub termination_reopened: bool,
}

/// Whether a new `terminated_on` (`None`: undone) reopens months: undoing a termination
/// or moving it later. A first termination, or one moved earlier, only withdraws.
pub fn reopens_termination(
    current: Option<chrono::NaiveDate>,
    requested: Option<chrono::NaiveDate>,
) -> bool {
    match (current, requested) {
        (Some(_), None) => true,
        (Some(old), Some(new)) => new > old,
        (None, _) => false,
    }
}

pub fn require_schedule_change(actor: &Actor, change: &ScheduleChange) -> Result<(), UseCaseError> {
    if change.has_salary && (change.admission_changed || change.termination_reopened) {
        require_write(actor)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{member, owner};

    #[test]
    fn undoing_a_termination_or_moving_the_admission_of_a_salaried_employee_is_a_salary_write() {
        let company_id = Uuid::now_v7();
        let manager = member(company_id, &["employee:update"]);
        let change = |has_salary, admission_changed, termination_reopened| ScheduleChange {
            has_salary,
            admission_changed,
            termination_reopened,
        };

        for (has, admission, reopened) in [(true, true, false), (true, false, true)] {
            assert!(matches!(
                require_schedule_change(&manager, &change(has, admission, reopened)),
                Err(UseCaseError::Forbidden("employee_payment:read"))
            ));
        }
        for (has, admission, reopened) in [(false, true, true), (true, false, false)] {
            assert!(require_schedule_change(&manager, &change(has, admission, reopened)).is_ok());
        }
        assert!(require_schedule_change(&owner(company_id), &change(true, true, true)).is_ok());
    }

    #[test]
    fn only_undoing_or_moving_a_termination_later_reopens_months() {
        let day = |text: &str| text.parse::<chrono::NaiveDate>().ok();

        assert!(reopens_termination(day("2026-10-31"), None));
        assert!(reopens_termination(day("2026-10-31"), day("2026-11-30")));
        assert!(!reopens_termination(day("2026-10-31"), day("2026-10-30")));
        assert!(!reopens_termination(day("2026-10-31"), day("2026-10-31")));
        assert!(!reopens_termination(None, day("2026-10-31")));
    }

    #[test]
    fn reading_needs_employee_payment_read_and_writing_also_create() {
        let company_id = Uuid::now_v7();
        let reader = member(company_id, &["employee_payment:read"]);
        let writer = member(
            company_id,
            &["employee_payment:read", "employee_payment:create"],
        );
        let creator = member(company_id, &["employee_payment:create"]);

        assert!(can_read(&owner(company_id)));
        assert!(require_write(&owner(company_id)).is_ok());
        assert!(can_read(&reader));
        assert!(matches!(
            require_write(&reader),
            Err(UseCaseError::Forbidden("employee_payment:create"))
        ));
        assert!(require_write(&writer).is_ok());
        assert!(!can_read(&creator));
        assert!(matches!(
            require_write(&creator),
            Err(UseCaseError::Forbidden("employee_payment:read"))
        ));
        assert!(matches!(
            require_read(&member(company_id, &[])),
            Err(UseCaseError::Forbidden("employee_payment:read"))
        ));
    }
}
