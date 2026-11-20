pub(crate) mod clean_up;
pub(crate) mod integration_key;
pub(crate) mod login_code;
pub(crate) mod session;

use shared_kernel::{Caller, CallerKind, UseCaseError};

pub(crate) fn require_system(caller: &Caller) -> Result<(), UseCaseError> {
    if matches!(caller.kind(), CallerKind::System) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("system"))
    }
}
