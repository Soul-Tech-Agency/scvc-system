mod answer_floor;
pub mod assistant;
pub mod clean_up;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod integration_key;
pub mod lockout_protection;
pub mod login_code;
mod login_source;
pub mod purge_user_credentials;
pub mod session;

use shared_kernel::{Caller, CallerKind, RepositoryError, UseCaseError};

use crate::enterprise::value_objects::login_code::code::Code;
use crate::enterprise::value_objects::secret::Secret;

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

fn randomness_failed(error: getrandom::Error) -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Unexpected(Box::new(error)))
}

fn random_code() -> Result<Code, UseCaseError> {
    Code::draw(getrandom::u32).map_err(randomness_failed)
}

fn random_secret() -> Result<Secret, UseCaseError> {
    Secret::generate(getrandom::fill).map_err(randomness_failed)
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn only_the_system_passes_require_system() {
        assert!(require_system(&Caller::system(None)).is_ok());
        for kind in [
            CallerKind::Anonymous,
            CallerKind::User(Uuid::now_v7()),
            CallerKind::Integration(Uuid::now_v7()),
        ] {
            assert!(matches!(
                require_system(&Caller::new(None, kind)),
                Err(UseCaseError::Forbidden("system"))
            ));
        }
    }

    #[test]
    fn random_codes_are_six_digits_and_vary() {
        let codes: Vec<String> = (0..20)
            .map(|_| random_code().unwrap().as_str().to_string())
            .collect();

        assert!(codes.iter().all(|code| code.len() == 6));
        assert!(codes.iter().any(|code| code != &codes[0]));
    }

    #[test]
    fn random_secrets_differ() {
        assert_ne!(random_secret().unwrap(), random_secret().unwrap());
    }
}
