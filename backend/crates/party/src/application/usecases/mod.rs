pub mod company;
pub mod company_link;
pub mod company_logo;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod member;
pub mod partner;
pub mod partner_document;
pub mod payment_account;
pub mod user;

use shared_kernel::{Caller, CallerKind, UseCaseError};

fn conflict(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Conflict {
        code,
        message: message.to_string(),
    }
}

fn require_system(caller: &Caller) -> Result<(), UseCaseError> {
    match caller.kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_system_passes_require_system() {
        assert!(require_system(&Caller::system(None)).is_ok());
        for kind in [
            CallerKind::Anonymous,
            CallerKind::User(uuid::Uuid::now_v7()),
            CallerKind::Integration(uuid::Uuid::now_v7()),
        ] {
            assert!(matches!(
                require_system(&Caller::new(None, kind)),
                Err(UseCaseError::Forbidden("system"))
            ));
        }
    }
}
