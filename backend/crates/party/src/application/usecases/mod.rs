pub mod company;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod member;
pub mod partner;
pub mod user;

use shared_kernel::UseCaseError;

fn conflict(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Conflict {
        code,
        message: message.to_string(),
    }
}
