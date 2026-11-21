use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::Purchase;
use crate::enterprise::value_objects::CommercialStatus;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CommercialFilter {
    pub(crate) partner_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) status: Option<CommercialStatus>,
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
}

#[async_trait]
pub(crate) trait PurchaseRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Purchase>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommercialFilter,
        page: &PageRequest,
    ) -> Result<Page<Purchase>, RepositoryError>;
}
