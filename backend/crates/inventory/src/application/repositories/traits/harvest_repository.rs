use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::Outcome;
use crate::enterprise::entities::Harvest;
use crate::enterprise::value_objects::Crop;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HarvestFilter {
    pub(crate) crop: Option<Crop>,
    pub(crate) date: Option<NaiveDate>,
    pub(crate) ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HarvestCost {
    pub(crate) product_id: Uuid,
    pub(crate) quantity: i64,
    pub(crate) cost: i64,
}

#[async_trait]
pub(crate) trait HarvestRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError>;
    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError>;
    async fn find_containing(
        &self,
        company_id: Uuid,
        crop: Crop,
        date: NaiveDate,
    ) -> Result<Option<Harvest>, RepositoryError>;
    async fn exists_name(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestFilter,
        page: &PageRequest,
    ) -> Result<Page<Harvest>, RepositoryError>;
    async fn register(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn update(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn remove(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn purge(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError>;
    async fn costs(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<HarvestCost>, RepositoryError>;
}
