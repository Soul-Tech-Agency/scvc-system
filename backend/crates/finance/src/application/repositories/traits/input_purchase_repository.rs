use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::input_delivery::Deliveries;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InputPurchaseFilter {
    pub supplier_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub status: Option<InputPurchaseStatus>,
    pub period: DatePeriod,
    pub in_barter: Option<bool>,
    /// Whether something of the purchase is still to come.
    pub pending_delivery: Option<bool>,
    /// With `alike_category_id`: of this supplier or of that category, either one.
    pub alike_supplier_id: Option<Uuid>,
    pub alike_category_id: Option<Uuid>,
}

#[async_trait]
pub trait InputPurchaseRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<InputPurchase>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<InputPurchase>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &InputPurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<InputPurchase>, RepositoryError>;

    /// Whether the freight is in the cost of a purchase that stands.
    async fn has_freight(
        &self,
        company_id: Uuid,
        freight_id: Uuid,
    ) -> Result<bool, RepositoryError>;

    /// Whether the freight came in a purchase already undone, which kept it because it was paid.
    async fn has_undone_freight(
        &self,
        company_id: Uuid,
        freight_id: Uuid,
    ) -> Result<bool, RepositoryError>;

    async fn barter_contracts(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, RepositoryError>;

    /// What came of each purchase that has a receipt or a closing, undone and reopened included.
    async fn deliveries(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Deliveries>, RepositoryError>;
}
