use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::harvest_closing::HarvestClosing;
use crate::enterprise::value_objects::closing_status::ClosingStatus;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HarvestClosingFilter {
    pub harvest_id: Option<Uuid>,
    pub status: Option<ClosingStatus>,
}

impl HarvestClosingFilter {
    #[cfg(test)]
    pub fn matches(&self, closing: &HarvestClosing) -> bool {
        self.harvest_id.is_none_or(|id| closing.harvest_id() == id)
            && self.status.is_none_or(|status| closing.status() == status)
    }
}

#[async_trait]
pub trait HarvestClosingRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<HarvestClosing>, RepositoryError>;

    async fn in_force(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Option<HarvestClosing>, RepositoryError>;

    async fn of_harvest(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<HarvestClosing>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestClosingFilter,
        page: &PageRequest,
    ) -> Result<Page<HarvestClosing>, RepositoryError>;
}
