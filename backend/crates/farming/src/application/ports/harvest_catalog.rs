use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogHarvest {
    pub id: Uuid,
    pub name: String,
    pub crop: String,
    pub season: Option<String>,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
}

#[async_trait]
pub trait HarvestCatalog: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CatalogHarvest>, UseCaseError>;
}
