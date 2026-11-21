pub(crate) mod harvest;
pub(crate) mod movement;
pub(crate) mod product;
pub(crate) mod stock_balance;

#[cfg(test)]
pub(crate) mod support {
    use std::collections::BTreeSet;

    use shared_kernel::{Actor, DomainError, UseCaseError};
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

    pub(crate) fn is_forbidden<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::Forbidden(_)))
    }

    pub(crate) fn is_not_found<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::NotFound(_)))
    }

    pub(crate) fn rule_code<T>(result: &Result<T, UseCaseError>) -> Option<&'static str> {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => Some(code),
            _ => None,
        }
    }

    pub(crate) fn invalid_field<T>(result: &Result<T, UseCaseError>) -> Option<&'static str> {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => Some(field),
            _ => None,
        }
    }
}
