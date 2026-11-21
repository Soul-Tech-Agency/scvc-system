use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::Freight;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FreightFilter {
    pub(crate) ticket_id: Option<Uuid>,
    pub(crate) carrier_id: Option<Uuid>,
    pub(crate) company_pays: Option<bool>,
    pub(crate) from: Option<DateTime<Utc>>,
    pub(crate) to: Option<DateTime<Utc>>,
}

#[async_trait]
pub(crate) trait FreightRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Freight>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &FreightFilter,
        page: &PageRequest,
    ) -> Result<Page<Freight>, RepositoryError>;
}
