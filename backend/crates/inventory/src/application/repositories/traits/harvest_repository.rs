use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::harvest::Harvest;
use crate::enterprise::value_objects::crop::Crop;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HarvestFilter {
    pub crop: Option<Crop>,
    pub date: Option<NaiveDate>,
}

#[async_trait]
pub trait HarvestRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError>;

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Harvest>, RepositoryError>;

    async fn of_crop(&self, company_id: Uuid, crop: Crop) -> Result<Vec<Harvest>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestFilter,
        page: &PageRequest,
    ) -> Result<Page<Harvest>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn has_stock(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn purge(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
