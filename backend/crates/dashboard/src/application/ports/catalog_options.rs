use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::harvest_calendar::Harvest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountOption {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductOption {
    pub id: Uuid,
    pub name: String,
    pub crop: Option<String>,
    pub unit_label: String,
}

#[async_trait]
pub trait CatalogOptions: Send + Sync {
    async fn accounts(&self, company_id: Uuid) -> Result<Vec<AccountOption>, UseCaseError>;

    async fn products(&self, company_id: Uuid) -> Result<Vec<ProductOption>, UseCaseError>;

    async fn harvests(&self, company_id: Uuid) -> Result<Vec<Harvest>, UseCaseError>;
}
