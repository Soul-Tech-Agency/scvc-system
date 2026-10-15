use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InputPurchaseFilter {
    pub supplier_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub status: Option<InputPurchaseStatus>,
    pub period: DatePeriod,
}

#[async_trait]
pub trait InputPurchaseRepository: Send + Sync {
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
