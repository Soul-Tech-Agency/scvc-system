//! Who reaches the salary (ADR 0015, Decision 7 and amendment `f6ce8bba`).
//!
//! The only place that decides it: `staff` checks `finance`'s permissions here and
//! nowhere else. If the user decides that `employee_payment:read` alone lets a manager
//! write the salary, only `WRITE` changes.

use shared_kernel::{Actor, UseCaseError};

pub const PAYMENT_READ: &str = "employee_payment:read";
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

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{member, owner};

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
