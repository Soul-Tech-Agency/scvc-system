//! ADR 0015 C1-S1b and Delta A.1: the use cases that create a Salário payment decide on what they
//! read of the employee's reference month, hand it to the unit of work as a `SalaryMonthGuard`,
//! and decide again when the month changed before the lock (at most `ROUNDS` times).

use shared_kernel::{RepositoryError, UseCaseError};

use crate::application::repositories::traits::unit_of_work::SALARY_MONTH_CHANGED;

pub const ROUNDS: usize = 3;

pub fn month_changed(error: &UseCaseError) -> bool {
    matches!(error, UseCaseError::Repository(RepositoryError::Conflict(code)) if code == SALARY_MONTH_CHANGED)
}

/// After `ROUNDS` decisions on a month that kept changing: the clerk's 409.
pub fn contention() -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Conflict("finance.contention".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_salary_month_conflict_is_decided_again() {
        assert!(month_changed(&UseCaseError::Repository(
            RepositoryError::Conflict(SALARY_MONTH_CHANGED.to_string())
        )));
        assert!(!month_changed(&UseCaseError::Repository(
            RepositoryError::Conflict("finance.titles".to_string())
        )));
        assert!(!month_changed(&contention()));
    }
}
