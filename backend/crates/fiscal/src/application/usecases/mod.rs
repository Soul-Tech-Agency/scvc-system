pub mod certificate;
pub mod company_fiscal;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod import;
pub mod invoice;
mod link_suggestion;
pub mod number_voiding;
pub mod partner_tax_profile;
pub mod product_tax;
pub mod profile;
pub mod tax_profile;
pub mod tax_rule;

use shared_kernel::{Actor, CallerKind, DomainError, UseCaseError};

fn conflict(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Conflict {
        code,
        message: message.to_string(),
    }
}

fn rule(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Rule {
        code,
        message: message.to_string(),
    })
}

pub(crate) fn invalid(field: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field,
        message: message.to_string(),
    })
}

fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    match actor.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

fn unique(mut ids: Vec<uuid::Uuid>) -> Vec<uuid::Uuid> {
    ids.sort();
    ids.dedup();
    ids
}
