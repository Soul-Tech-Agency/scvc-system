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

impl DomainError {
    pub fn invalid(field: &'static str, message: impl Into<String>) -> Self {
        Self::Invalid {
            field,
            message: message.into(),
        }
    }

    pub fn rule(code: &'static str, message: impl Into<String>) -> Self {
        Self::Rule {
            code,
            message: message.into(),
        }
    }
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

    #[test]
    fn domain_error_converts_into_use_case_error() {
        let error: UseCaseError = DomainError::invalid("name", "Informe o nome.").into();

        assert!(matches!(
            error,
            UseCaseError::Domain(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn repository_error_converts_into_use_case_error() {
        let error: UseCaseError = RepositoryError::Conflict("users_email".into()).into();

        assert!(matches!(
            error,
            UseCaseError::Repository(RepositoryError::Conflict(_))
        ));
    }

    #[test]
    fn rule_displays_its_message() {
        let error = DomainError::rule("insufficient_stock", "Saldo insuficiente.");

        assert_eq!(error.to_string(), "Saldo insuficiente.");
    }
}
