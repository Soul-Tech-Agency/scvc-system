use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::producer_grain::ProducerGrain;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurchaseFilter {
    pub producer_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub status: Option<CommercialStatus>,
    pub period: DatePeriod,
    pub contract_id: Option<Uuid>,
}

/// The purchases saved of one producer's grain.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GrainPurchases {
    /// All of them, undone or not, so that one saved meanwhile always shows.
    pub count: i64,
    /// The ones whose movement has not come back from the stock, with their grams.
    pub waiting: Vec<(Uuid, i64)>,
}

#[async_trait]
pub trait PurchaseRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Purchase>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Purchase>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<Purchase>, RepositoryError>;

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Purchase>, RepositoryError>;

    async fn of_grain(&self, grain: &ProducerGrain) -> Result<GrainPurchases, RepositoryError>;
}
