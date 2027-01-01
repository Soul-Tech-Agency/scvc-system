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

/// A live title that looks like the one being saved, in `possible_duplicate_title`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
pub struct ErrorDuplicateTitle {
    /// `null` when the caller may not see the title
    #[cfg_attr(feature = "http", schema(required = true))]
    pub id: Option<uuid::Uuid>,
    /// `null` when the caller may not see the title
    #[cfg_attr(feature = "http", schema(required = true))]
    pub description: Option<String>,
    /// The total, in cents
    pub amount: i64,
    /// The first installment's due date
    pub due_on: chrono::NaiveDate,
}

/// Something already registered with the partner and the amount of what is being saved, in
/// `possible_duplicate_title`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
pub struct ErrorRegistered {
    /// `purchase`, `input_purchase`, `freight`, or `title` for an account typed by hand
    #[cfg_attr(feature = "http", schema(example = "input_purchase"))]
    pub kind: String,
    /// `null` without the permission to read its kind
    #[cfg_attr(feature = "http", schema(required = true))]
    pub id: Option<uuid::Uuid>,
    /// `null` without the permission to read its kind
    #[cfg_attr(
        feature = "http",
        schema(required = true, example = "Compra de insumos de 10/12/2026")
    )]
    pub label: Option<String>,
    pub date: chrono::NaiveDate,
    /// The total, in cents; of a `sale_trip`, `null` without the permission to read its kind or
    /// while the purchase has no price
    #[cfg_attr(feature = "http", schema(required = true))]
    pub amount: Option<i64>,
    /// `same_amount`, or `sale_trip` for the purchase of a delivery of the note's sale
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "http", schema(example = "same_amount"))]
    pub reason: Option<String>,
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
    NotFound,
    Conflict,
    Gone,
    UnprocessableEntity,
    ServiceUnavailable,
}

/// ADR 0041 §6c: a contract taken past its quantity by a refused allocation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "http", derive(utoipa::ToSchema))]
pub struct ErrorOverContract {
    pub contract_id: uuid::Uuid,
    #[cfg_attr(feature = "http", schema(example = "015"))]
    pub number: String,
    /// The quantity past the contract's, in grams (> 0).
    #[cfg_attr(feature = "http", schema(example = 1500000, minimum = 1))]
    pub excess: i64,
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
    pub duplicates: Vec<ErrorDuplicateTitle>,
    pub registered: Vec<ErrorRegistered>,
    pub title_id: Option<uuid::Uuid>,
    pub contract_id: Option<uuid::Uuid>,
    pub purchase_id: Option<uuid::Uuid>,
    pub input_purchase_id: Option<uuid::Uuid>,
    pub ticket_id: Option<uuid::Uuid>,
    pub over_contract: Vec<ErrorOverContract>,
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
            duplicates: Vec::new(),
            registered: Vec::new(),
            title_id: None,
            contract_id: None,
            purchase_id: None,
            input_purchase_id: None,
            ticket_id: None,
            over_contract: Vec::new(),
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

    pub fn with_title(mut self, title_id: uuid::Uuid) -> Self {
        self.title_id = Some(title_id);
        self
    }

    pub fn with_contract(mut self, contract_id: uuid::Uuid) -> Self {
        self.contract_id = Some(contract_id);
        self
    }

    pub fn with_purchase(mut self, purchase_id: uuid::Uuid) -> Self {
        self.purchase_id = Some(purchase_id);
        self
    }

    pub fn with_input_purchase(mut self, input_purchase_id: uuid::Uuid) -> Self {
        self.input_purchase_id = Some(input_purchase_id);
        self
    }

    pub fn with_ticket(mut self, ticket_id: uuid::Uuid) -> Self {
        self.ticket_id = Some(ticket_id);
        self
    }

    pub fn with_registered(mut self, registered: Vec<ErrorRegistered>) -> Self {
        self.registered = registered;
        self
    }

    pub fn with_over_contract(mut self, over_contract: Vec<ErrorOverContract>) -> Self {
        self.over_contract = over_contract;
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
    #[error("{}", .0.message)]
    Detailed(Box<Detailed>),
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

/// The failures a scheduled run went on after, as the error that ends it: a run that left work
/// undone never looks finished.
#[derive(Debug)]
pub struct RunFailures(Vec<UseCaseError>);

impl RunFailures {
    pub fn check(failures: Vec<UseCaseError>) -> Result<(), UseCaseError> {
        if failures.is_empty() {
            return Ok(());
        }
        Err(RepositoryError::Unexpected(Box::new(Self(failures))).into())
    }

    pub fn failures(&self) -> &[UseCaseError] {
        &self.0
    }
}

impl std::fmt::Display for RunFailures {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} failed", self.0.len())?;
        match self.0.first() {
            Some(first) => write!(formatter, "; the first: {first}"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for RunFailures {}

/// The error under an error, for the logs: `Unexpected` says nothing of what happened. One of the
/// database gives its code, and one of a JSON its kind and place, never the text of either.
pub fn root_cause(error: &(dyn std::error::Error + 'static)) -> String {
    let mut cause = error;
    loop {
        #[cfg(feature = "postgres")]
        if let Some(sqlx::Error::Database(refused)) = cause.downcast_ref() {
            return format!("database error {}", refused.code().unwrap_or_default());
        }
        if let Some(json) = cause.downcast_ref::<serde_json::Error>() {
            return format!(
                "json error {:?} at line {} column {}",
                json.classify(),
                json.line(),
                json.column()
            );
        }
        let Some(source) = cause.source() else {
            return cause.to_string();
        };
        cause = source;
    }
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

    #[sqlx::test(migrations = false)]
    async fn a_database_error_gives_its_code_and_never_the_value(pool: sqlx::PgPool) {
        let refused = sqlx::query("SELECT 'Maria'::uuid")
            .execute(&pool)
            .await
            .unwrap_err();
        let error = UseCaseError::from(RepositoryError::Unexpected(Box::new(refused)));

        assert_eq!(root_cause(&error), "database error 22P02");
    }

    #[test]
    fn a_json_error_gives_its_kind_and_place_and_never_the_value() {
        let wrong = serde_json::from_str::<i32>("\"Maria\"").unwrap_err();
        let error = RepositoryError::Unexpected(Box::new(wrong));

        let logged = root_cause(&error);

        assert!(logged.starts_with("json error Data at line 1 column "));
        assert!(!logged.contains("Maria"));
    }

    #[test]
    fn another_error_gives_its_own_text() {
        let error = RepositoryError::Unexpected("the storage is closed".into());

        assert_eq!(root_cause(&error), "the storage is closed");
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
