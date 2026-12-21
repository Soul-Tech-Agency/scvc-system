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

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
pub struct PathMessage {
    pub path: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<usize>,
}

impl PathMessage {
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            message: message.into(),
            offset: None,
        }
    }

    pub fn at_offset(mut self, offset: usize) -> Self {
        self.offset = Some(offset);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailedStatus {
    Conflict,
    UnprocessableEntity,
    ServiceUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detailed {
    pub status: DetailedStatus,
    pub code: &'static str,
    pub message: String,
    pub field: Option<String>,
    pub details: Vec<PathMessage>,
    pub fields: Vec<Option<String>>,
    pub block: Option<String>,
    pub excess_mm: Option<String>,
    pub conflicting_template_id: Option<uuid::Uuid>,
    pub page_count: Option<u32>,
}

impl Detailed {
    pub fn new(status: DetailedStatus, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            field: None,
            details: Vec::new(),
            fields: Vec::new(),
            block: None,
            excess_mm: None,
            conflicting_template_id: None,
            page_count: None,
        }
    }

    pub fn with_field(mut self, field: impl Into<String>) -> Self {
        self.field = Some(field.into());
        self
    }

    pub fn with_details(mut self, details: Vec<PathMessage>) -> Self {
        self.details = details;
        self
    }

    pub fn with_page_count(mut self, page_count: u32) -> Self {
        self.page_count = Some(page_count);
        self
    }
}

impl From<Detailed> for UseCaseError {
    fn from(detailed: Detailed) -> Self {
        UseCaseError::Detailed(Box::new(detailed))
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
    #[error("{}", .0.message)]
    Detailed(Box<Detailed>),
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
    fn a_detailed_error_displays_its_message_and_starts_with_no_optional_field() {
        let detailed = Detailed::new(
            DetailedStatus::UnprocessableEntity,
            "document_too_long",
            "O documento passa de 10 páginas.",
        );
        assert_eq!(detailed.field, None);
        assert!(detailed.details.is_empty() && detailed.fields.is_empty());
        assert_eq!(
            (detailed.block.as_ref(), detailed.excess_mm.as_ref()),
            (None, None)
        );
        assert_eq!(
            (detailed.conflicting_template_id, detailed.page_count),
            (None, None)
        );

        let error = UseCaseError::from(detailed);

        assert_eq!(error.to_string(), "O documento passa de 10 páginas.");
        assert!(matches!(error, UseCaseError::Detailed(_)));
    }

    #[test]
    fn on_field_leaves_a_detailed_error_as_it_is() {
        let error = UseCaseError::from(Detailed::new(
            DetailedStatus::Conflict,
            "conflict",
            "Mensagem.",
        ))
        .on_field("name");
        assert!(matches!(error, UseCaseError::Detailed(detailed) if detailed.field.is_none()));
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
