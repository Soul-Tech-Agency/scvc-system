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
    /// What one bag or big bag of a seed weighs.
    pub package_grams: Option<i64>,
}

impl ProductInfo {
    pub fn is_grain(&self) -> bool {
        self.category == GRAIN
    }
}

/// A product an older record names: it may have been removed since then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedProductInfo {
    pub product: ProductInfo,
    pub removed: bool,
}

#[async_trait]
pub trait ProductCatalog: Send + Sync {
    async fn find(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<ProductInfo>, UseCaseError>;

    /// `find` with the removed ones; one deleted for good is in neither.
    async fn find_even_removed(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<RecordedProductInfo>, UseCaseError>;

    /// The grains of the company, not removed, whose subcategory is the harvest's crop.
    async fn grains_of_crop(
        &self,
        company_id: Uuid,
        crop: &str,
    ) -> Result<Vec<ProductInfo>, UseCaseError>;
}
