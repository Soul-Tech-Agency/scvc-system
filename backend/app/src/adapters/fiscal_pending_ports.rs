use shared_kernel::UseCaseError;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("{port} is not integrated yet")]
pub struct NotIntegrated {
    pub port: &'static str,
}

pub fn not_integrated(port: &'static str) -> UseCaseError {
    UseCaseError::Gateway {
        service: "fiscal_integration",
        source: Box::new(NotIntegrated { port }),
    }
}

#[cfg(test)]
pub fn refused_by(error: UseCaseError) -> Option<&'static str> {
    match error {
        UseCaseError::Gateway {
            service: "fiscal_integration",
            source,
        } => source
            .downcast_ref::<NotIntegrated>()
            .map(|refusal| refusal.port),
        _ => None,
    }
}
