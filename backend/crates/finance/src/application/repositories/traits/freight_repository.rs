use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::freight::Freight;
use crate::enterprise::value_objects::period::DatePeriod;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FreightFilter {
    pub ticket_id: Option<Uuid>,
    pub carrier_id: Option<Uuid>,
    pub company_pays: Option<bool>,
    pub period: DatePeriod,
}

#[async_trait]
pub trait FreightRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Freight>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &FreightFilter,
        page: &PageRequest,
    ) -> Result<Page<Freight>, RepositoryError>;
}
