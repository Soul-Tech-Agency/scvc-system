use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::InputPurchase;
use crate::enterprise::value_objects::InputPurchaseStatus;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InputPurchaseFilter {
    pub(crate) supplier_id: Option<Uuid>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) status: Option<InputPurchaseStatus>,
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
}

#[async_trait]
pub(crate) trait InputPurchaseRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<InputPurchase>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &InputPurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<InputPurchase>, RepositoryError>;
}
