#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("invalid {field}: {message}")]
    Invalid {
        field: &'static str,
        message: String,
    },
    #[error("{message}")]
    Rule { code: &'static str, message: String },
}

#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("unexpected repository error")]
    Unexpected(#[source] Box<dyn std::error::Error + Send + Sync>),
}

#[derive(Debug, thiserror::Error)]
pub enum UseCaseError {
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error("unauthenticated")]
    Unauthenticated,
    #[error("missing permission: {0}")]
    Forbidden(&'static str),
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{message}")]
    Conflict { code: &'static str, message: String },
    #[error("{message}")]
    RateLimited { code: &'static str, message: String },
    #[error("{service} failed")]
    Gateway {
        service: &'static str,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn domain_error() -> Result<(), DomainError> {
        Err(DomainError::Rule {
            code: "insufficient_stock",
            message: "Saldo insuficiente.".to_string(),
        })
    }

    fn repository_error() -> Result<(), RepositoryError> {
        Err(RepositoryError::Conflict("users_email_key".to_string()))
    }

    fn usecase_from_domain() -> Result<(), UseCaseError> {
        domain_error()?;
        Ok(())
    }

    fn usecase_from_repository() -> Result<(), UseCaseError> {
        repository_error()?;
        Ok(())
    }

    #[test]
    fn question_mark_converts_domain_errors() {
        assert!(matches!(
            usecase_from_domain(),
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "insufficient_stock",
                ..
            }))
        ));
    }

    #[test]
    fn question_mark_converts_repository_errors() {
        assert!(matches!(
            usecase_from_repository(),
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
    }

    #[test]
    fn rule_displays_its_message() {
        let error = DomainError::Rule {
            code: "insufficient_stock",
            message: "Saldo insuficiente.".to_string(),
        };

        assert_eq!(error.to_string(), "Saldo insuficiente.");
    }
}
