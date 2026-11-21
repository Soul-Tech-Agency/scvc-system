pub(crate) mod change_record;
pub(crate) mod partition;
pub(crate) mod records;
pub(crate) mod request_record;

use shared_kernel::{Caller, CallerKind, RepositoryError, UseCaseError};

const MAX_REGISTER_ATTEMPTS: usize = 3;

fn require_system(caller: &Caller) -> Result<(), UseCaseError> {
    if matches!(caller.kind(), CallerKind::System) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("system"))
    }
}

fn purged_while_registering() -> UseCaseError {
    RepositoryError::Conflict("purged_subjects".into()).into()
}

#[cfg(test)]
pub(crate) mod support {
    use std::collections::BTreeSet;

    use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
    use uuid::Uuid;

    pub(crate) fn owner(company_id: Uuid) -> Actor {
        Actor::user(None, Uuid::now_v7(), company_id, true, BTreeSet::new())
    }

    pub(crate) fn restricted(company_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            None,
            Uuid::now_v7(),
            company_id,
            false,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    pub(crate) fn user_caller() -> Caller {
        Caller::new(None, CallerKind::User(Uuid::now_v7()))
    }

    pub(crate) fn is_forbidden<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::Forbidden(_)))
    }

    pub(crate) fn is_not_found<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::NotFound(_)))
    }
}
