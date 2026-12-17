use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, UseCaseError};
use uuid::Uuid;

pub const ENTITY: &str = "tax_rule";
pub const ACTION_PREFIX: &str = "fiscal.tax_rule.";

#[derive(Debug, Clone, PartialEq)]
pub struct TaxRuleChange {
    pub action: String,
    pub actor_name: Option<String>,
    pub by_assistant: bool,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    pub at: DateTime<Utc>,
}

/// The audit trail of one tax rule, read by the app from the audit records.
///
/// The app's implementation must:
/// - read only the records with this `company_id`, entity [`ENTITY`] (`'tax_rule'`) and
///   `entity_id = rule_id`;
/// - keep only the actions starting with [`ACTION_PREFIX`], matched with
///   `left(action, length($prefix)) = $prefix` or with a `LIKE` whose `_`, `%` and `\` are
///   escaped, because `_` in the prefix is a `LIKE` wildcard;
/// - order the newest first, with a stable tiebreak (the record's id) for equal times;
/// - honour the [`PageRequest`], which never asks for more than 100 items;
/// - fill `actor_name` with the user's current name from `ActorDirectory` when a user acted,
///   and leave it `None` for an integration key or the system;
/// - take `by_assistant` from the record;
/// - return `before` and `after` as stored, and never the IP, the user agent or any other
///   request data;
/// - answer a failed audit read with [`UseCaseError::Gateway`] (502).
#[async_trait]
pub trait TaxRuleHistory: Send + Sync {
    async fn changes(
        &self,
        company_id: Uuid,
        rule_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<TaxRuleChange>, UseCaseError>;
}

pub struct UnwiredTaxRuleHistory;

#[async_trait]
impl TaxRuleHistory for UnwiredTaxRuleHistory {
    async fn changes(
        &self,
        _company_id: Uuid,
        _rule_id: Uuid,
        _page: &PageRequest,
    ) -> Result<Page<TaxRuleChange>, UseCaseError> {
        Err(UseCaseError::Gateway {
            service: "audit",
            source: "the tax rule history is not wired".into(),
        })
    }
}
