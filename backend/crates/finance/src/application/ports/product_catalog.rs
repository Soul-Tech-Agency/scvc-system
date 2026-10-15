use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

pub const GRAIN: &str = "grain";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductInfo {
    pub id: Uuid,
    pub name: String,
    pub category: String,
    pub subcategory: Option<String>,
    pub unit: String,
}

impl ProductInfo {
    pub fn is_grain(&self) -> bool {
        self.category == GRAIN
    }
}

#[async_trait]
pub trait ProductCatalog: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<ProductInfo>, UseCaseError>;
}
