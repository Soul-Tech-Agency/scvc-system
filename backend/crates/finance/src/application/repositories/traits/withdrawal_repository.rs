use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::CommercialFilter;
use crate::enterprise::entities::Withdrawal;

#[async_trait]
pub(crate) trait WithdrawalRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<Withdrawal>, RepositoryError>;
    async fn find_by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError>;
    async fn pending(&self, company_id: Uuid) -> Result<Vec<Withdrawal>, RepositoryError>;
    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommercialFilter,
        page: &PageRequest,
    ) -> Result<Page<Withdrawal>, RepositoryError>;
}
