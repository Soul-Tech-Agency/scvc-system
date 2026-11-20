pub(crate) mod company;
pub(crate) mod member;
pub(crate) mod partner;
pub(crate) mod user;

use shared_kernel::{Caller, CallerKind, UseCaseError};

fn require_system(caller: &Caller) -> Result<(), UseCaseError> {
    if matches!(caller.kind(), CallerKind::System) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("system"))
    }
}

#[cfg(test)]
pub(crate) mod support {
    use std::collections::BTreeSet;

    use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
    use uuid::Uuid;

    pub(crate) const CATALOG: &[&str] = crate::PERMISSIONS;

    pub(crate) fn owner(company_id: Uuid, user_id: Uuid) -> Actor {
        Actor::user(None, user_id, company_id, true, BTreeSet::new())
    }

    pub(crate) fn restricted(company_id: Uuid, user_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            None,
            user_id,
            company_id,
            false,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    pub(crate) fn user_caller(user_id: Uuid) -> Caller {
        Caller::new(None, CallerKind::User(user_id))
    }

    pub(crate) fn anonymous() -> Caller {
        Caller::new(None, CallerKind::Anonymous)
    }

    pub(crate) fn is_forbidden<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::Forbidden(_)))
    }

    pub(crate) fn is_not_found<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::NotFound(_)))
    }

    pub(crate) fn rule_code<T>(result: &Result<T, UseCaseError>) -> Option<&'static str> {
        match result {
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule { code, .. })) => {
                Some(code)
            }
            _ => None,
        }
    }
}
