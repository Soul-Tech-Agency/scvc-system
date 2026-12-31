use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogProduct {
    pub id: Uuid,
    pub name: String,
    pub measured_in_kilograms: bool,
    pub category: String,
    pub subcategory: Option<String>,
    pub unit: String,
}

impl CatalogProduct {
    /// Only grain is kept by harvest in the stock.
    pub fn is_grain(&self) -> bool {
        self.category == "grain"
    }

    /// Corn and soybean usually come with discounts, so an entry without one is checked.
    pub fn expects_discounts(&self) -> bool {
        self.is_grain() && matches!(self.subcategory.as_deref(), Some("corn" | "soybean"))
    }
}

#[async_trait]
pub trait ProductCatalog: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CatalogProduct>, UseCaseError>;

    /// The company's products whose name contains the term (removed ones
    /// included), the first `limit` by name. Until `app` answers it, none.
    async fn search_ids(
        &self,
        _company_id: Uuid,
        _term: &str,
        _limit: u32,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(Vec::new())
    }
}
