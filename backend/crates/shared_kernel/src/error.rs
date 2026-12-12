use std::borrow::Cow;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverContract {
    pub contract_id: uuid::Uuid,
    pub number: String,
    pub excess: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrorKeys {
    pub title_id: Option<uuid::Uuid>,
    pub contract_id: Option<uuid::Uuid>,
    pub over_contract: Vec<OverContract>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockShortfall {
    pub index: usize,
    pub line: usize,
    pub product_id: uuid::Uuid,
    pub owner_id: Option<uuid::Uuid>,
    pub harvest_id: Option<uuid::Uuid>,
    pub unit: String,
    pub current: i64,
    pub resulting: i64,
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
    #[error("{message}")]
    FieldRule {
        code: &'static str,
        field: &'static str,
        message: String,
    },
    #[error("missing permission: {permission}")]
    ForbiddenBecause {
        permission: &'static str,
        message: String,
    },
    #[error("{message}")]
    StockShortfall {
        code: &'static str,
        message: String,
        field: &'static str,
        shortfall: Box<StockShortfall>,
        shows_balances: bool,
    },
    /// A business refusal (422) that names its sub-case (`error.reason`)
    /// and, for a closed harvest, the harvest (`error.harvest_id`, ADR 0032 D5).
    #[error("{message}")]
    Refused {
        code: &'static str,
        message: String,
        reason: Option<&'static str>,
        harvest_id: Option<uuid::Uuid>,
    },
    #[error("{message}")]
    Detailed {
        code: &'static str,
        message: String,
        field: Option<Cow<'static, str>>,
        keys: Box<ErrorKeys>,
    },
    #[error("item {index}: {error}")]
    AtIndex {
        index: usize,
        error: Box<UseCaseError>,
    },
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

impl UseCaseError {
    pub fn at_index(self, index: usize) -> Self {
        match self {
            UseCaseError::AtIndex { .. } => self,
            other => UseCaseError::AtIndex {
                index,
                error: Box::new(other),
            },
        }
    }

    pub fn on_field(self, field: &'static str) -> Self {
        match self {
            UseCaseError::Domain(DomainError::Rule { code, message }) => UseCaseError::FieldRule {
                code,
                field,
                message,
            },
            other => other,
        }
    }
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

    #[test]
    fn detailed_displays_its_message() {
        let error = UseCaseError::Detailed {
            code: "title_has_settlements",
            message: "Esta conta já tem baixa.".to_string(),
            field: Some(Cow::Owned(format!("allocations[{}].quantity", 2))),
            keys: Box::default(),
        };

        assert_eq!(error.to_string(), "Esta conta já tem baixa.");
    }

    #[test]
    fn on_field_names_the_field_of_a_rule_and_keeps_every_other_error() {
        let rule = UseCaseError::from(DomainError::Rule {
            code: "account_has_transactions",
            message: "Mensagem.".to_string(),
        })
        .on_field("opening_on");
        assert!(matches!(
            rule,
            UseCaseError::FieldRule {
                code: "account_has_transactions",
                field: "opening_on",
                ..
            }
        ));
        assert!(matches!(
            UseCaseError::NotFound("account").on_field("opening_on"),
            UseCaseError::NotFound("account")
        ));
    }
}
