use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::brokerage_repository::BrokerageRepository;
use crate::enterprise::entities::brokerage::Brokerage;

#[async_trait]
impl BrokerageRepository for FakeFinance {
    async fn current_of(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<Brokerage>, RepositoryError> {
        Ok(self
            .state()
            .brokerages
            .iter()
            .filter(|brokerage| {
                brokerage.company_id() == company_id
                    && brokerage.is_current()
                    && contract_ids.contains(&brokerage.contract_id())
            })
            .cloned()
            .collect())
    }

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Brokerage>, RepositoryError> {
        let mut brokerages: Vec<Brokerage> = self
            .state()
            .brokerages
            .iter()
            .filter(|brokerage| {
                brokerage.company_id() == company_id && brokerage.contract_id() == contract_id
            })
            .cloned()
            .collect();
        brokerages.sort_by_key(|brokerage| (brokerage.created_at(), brokerage.id()));
        Ok(brokerages)
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Brokerage>, RepositoryError> {
        Ok(self
            .state()
            .brokerages
            .iter()
            .filter(|brokerage| {
                brokerage.company_id() == company_id && ids.contains(&brokerage.id())
            })
            .cloned()
            .collect())
    }
}
