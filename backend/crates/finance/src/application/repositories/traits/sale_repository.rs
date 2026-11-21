use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::CommercialFilter;
use crate::enterprise::entities::Sale;

#[async_trait]
pub(crate) trait SaleRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Sale>, RepositoryError>;
    async fn find_by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Sale>, RepositoryError>;
    async fn waiting_for_board(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<Sale>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommercialFilter,
        page: &PageRequest,
    ) -> Result<Page<Sale>, RepositoryError>;
}
