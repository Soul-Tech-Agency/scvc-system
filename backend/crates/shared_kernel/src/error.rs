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

/// ADR 0045 D9: the scope of a `period_closed` refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum PeriodScope {
    Account,
    Month,
    Intercompany,
}

/// ADR 0045 D9: a required account still open, in `month_accounts_open`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
pub struct ErrorOpenAccount {
    pub id: uuid::Uuid,
    pub name: String,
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
    /// ADR 0045 R8.3 f: a write refused under the period lock. It converts into
    /// `UseCaseError::PeriodClosed`, so every writer answers 422 `period_closed`.
    #[error("{message}")]
    PeriodClosed {
        message: String,
        scope: PeriodScope,
        month: chrono::NaiveDate,
        account_id: Option<uuid::Uuid>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum UseCaseError {
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error(transparent)]
    Repository(RepositoryError),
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
    /// ADR 0045 R8.2: a write into a closed period (422 `period_closed`); `month` is the
    /// refused month, `account_id` is set only for `PeriodScope::Account`.
    #[error("{message}")]
    PeriodClosed {
        message: String,
        scope: PeriodScope,
        month: chrono::NaiveDate,
        account_id: Option<uuid::Uuid>,
    },
    /// ADR 0045 D9, R11.3: a close refusal (422) with its month (`period_close_order`,
    /// `statement_incomplete_period`), its differences (`period_not_reconciled`), or the
    /// required accounts still open (`month_accounts_open`).
    #[error("{message}")]
    CloseRefused {
        code: &'static str,
        message: String,
        month: Option<chrono::NaiveDate>,
        differences: Option<u16>,
        difference_cents: Option<i64>,
        #[allow(clippy::box_collection)]
        open_accounts: Option<Box<Vec<ErrorOpenAccount>>>,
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

impl From<RepositoryError> for UseCaseError {
    fn from(error: RepositoryError) -> Self {
        match error {
            RepositoryError::PeriodClosed {
                message,
                scope,
                month,
                account_id,
            } => UseCaseError::PeriodClosed {
                message,
                scope,
                month,
                account_id,
            },
            other => UseCaseError::Repository(other),
        }
    }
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
    fn a_period_refusal_of_a_repository_becomes_the_use_case_s() {
        let month = chrono::NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        let account_id = uuid::Uuid::now_v7();
        let error = UseCaseError::from(RepositoryError::PeriodClosed {
            message: "A conta Caixa está fechada em 10/2026.".to_string(),
            scope: PeriodScope::Account,
            month,
            account_id: Some(account_id),
        });

        assert!(matches!(
            error,
            UseCaseError::PeriodClosed { scope: PeriodScope::Account, month: m, account_id: Some(id), .. }
                if m == month && id == account_id
        ));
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
