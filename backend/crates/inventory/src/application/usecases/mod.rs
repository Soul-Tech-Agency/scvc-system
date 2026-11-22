pub(crate) mod harvest;
pub(crate) mod movement;
pub(crate) mod product;
pub(crate) mod stock_balance;

use shared_kernel::{DomainError, UseCaseError};

use crate::application::repositories::{Outcome, Refusal};
use crate::enterprise::value_objects::rules;

pub(crate) const MAX_AMOUNT: i64 = 1_000_000_000_000_000;

pub(crate) fn too_large(field: &'static str) -> DomainError {
    DomainError::invalid(field, "Valor grande demais.")
}

pub(crate) fn accepted<T>(outcome: Outcome<T>) -> Result<T, UseCaseError> {
    let refusal = match outcome {
        Outcome::Done(value) => return Ok(value),
        Outcome::Refused(refusal) => refusal,
    };
    Err(match refusal {
        Refusal::InsufficientStock => rules::insufficient_stock().into(),
        Refusal::TooLarge => too_large("quantity").into(),
        Refusal::ProductHasStock => rules::product_has_stock().into(),
        Refusal::ProductInUse => rules::product_in_use().into(),
        Refusal::ProductNameInUse => rules::product_name_in_use().into(),
        Refusal::ProductNotFound => UseCaseError::NotFound("product"),
        Refusal::HarvestOverlap => rules::harvest_overlap().into(),
        Refusal::HarvestHasStock => rules::harvest_has_stock().into(),
        Refusal::HarvestInUse => rules::harvest_in_use().into(),
        Refusal::HarvestNameInUse => rules::harvest_name_in_use().into(),
        Refusal::HarvestNotFound => UseCaseError::NotFound("harvest"),
        Refusal::NotReversible => rules::movement_not_reversible().into(),
        Refusal::AlreadyProcessed => UseCaseError::Conflict {
            code: "already_processed",
            message: "Evento já processado.".into(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_become_rules_or_not_found() {
        let rule = |refusal| match accepted::<()>(Outcome::Refused(refusal)) {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => Some(code),
            _ => None,
        };

        assert_eq!(rule(Refusal::InsufficientStock), Some("insufficient_stock"));
        assert_eq!(rule(Refusal::ProductNameInUse), Some("name_in_use"));
        assert_eq!(rule(Refusal::HarvestNameInUse), Some("name_in_use"));
        assert_eq!(
            rule(Refusal::NotReversible),
            Some("movement_not_reversible")
        );
        assert!(matches!(
            accepted::<()>(Outcome::Refused(Refusal::ProductNotFound)),
            Err(UseCaseError::NotFound("product"))
        ));
        assert!(matches!(
            accepted::<()>(Outcome::Refused(Refusal::HarvestNotFound)),
            Err(UseCaseError::NotFound("harvest"))
        ));
        assert!(matches!(
            accepted::<()>(Outcome::Refused(Refusal::TooLarge)),
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "quantity",
                ..
            }))
        ));
        assert_eq!(accepted(Outcome::Done(7)).ok(), Some(7));
    }
}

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
