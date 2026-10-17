use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::entities::brokerage::Brokerage;

#[async_trait]
pub trait BrokerageRepository: Send + Sync {
    async fn current_of(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<Brokerage>, RepositoryError>;

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Brokerage>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Brokerage>, RepositoryError>;
}
