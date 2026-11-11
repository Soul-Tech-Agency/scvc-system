use shared_kernel::{RepositoryError, UseCaseError};

/// A finance port the app does not answer yet. It is our gap, not an external failure: it
/// answers 500 `internal` (never `Gateway`/502), and the kernel logs the port name.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("{port} is not integrated yet")]
pub struct NotIntegrated {
    pub port: &'static str,
}

pub fn not_integrated(port: &'static str) -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Unexpected(Box::new(NotIntegrated {
        port,
    })))
}

#[cfg(test)]
pub fn refused_by(error: UseCaseError) -> Option<&'static str> {
    match error {
        UseCaseError::Repository(RepositoryError::Unexpected(source)) => source
            .downcast_ref::<NotIntegrated>()
            .map(|refusal| refusal.port),
        _ => None,
    }
}
