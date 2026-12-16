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
