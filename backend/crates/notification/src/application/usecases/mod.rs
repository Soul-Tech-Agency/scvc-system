pub(crate) mod delivery;

use shared_kernel::{CallerKind, UseCaseError};

fn require_system(kind: &CallerKind) -> Result<(), UseCaseError> {
    if matches!(kind, CallerKind::System) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("system"))
    }
}
