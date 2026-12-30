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

    /// Soybean has none (user): a load beyond the stock is an entry not recorded yet.
    pub fn has_technical_surplus(&self) -> bool {
        self.subcategory.as_deref() != Some("soybean")
    }
}

#[async_trait]
pub trait ProductCatalog: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<ProductInfo>, UseCaseError>;

    /// The grains of the company, not removed, whose subcategory is the harvest's crop.
    async fn grains_of_crop(
        &self,
        company_id: Uuid,
        crop: &str,
    ) -> Result<Vec<ProductInfo>, UseCaseError>;
}
