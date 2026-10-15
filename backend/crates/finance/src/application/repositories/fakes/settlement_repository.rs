use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::settlement_repository::{
    SettlementFilter, SettlementRepository,
};
use crate::enterprise::entities::settlement::Settlement;

#[async_trait]
impl SettlementRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Settlement>, RepositoryError> {
        Ok(self
            .state()
            .settlements
            .iter()
            .find(|settlement| {
                settlement.company_id() == company_id
                    && settlement.id() == id
                    && !settlement.is_removed()
            })
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SettlementFilter,
        page: &PageRequest,
    ) -> Result<Page<Settlement>, RepositoryError> {
        let mut settlements: Vec<Settlement> = self
            .state()
            .settlements
            .iter()
            .filter(|settlement| settlement.company_id() == company_id && !settlement.is_removed())
            .filter(|settlement| {
                filter.title_id.is_none_or(|id| settlement.title_id() == id)
                    && filter
                        .account_id
                        .is_none_or(|id| settlement.account_id() == id)
                    && filter.period.contains(settlement.settled_on())
            })
            .cloned()
            .collect();
        settlements.sort_by_key(|settlement| {
            std::cmp::Reverse((
                settlement.settled_on(),
                settlement.created_at(),
                settlement.id(),
            ))
        });
        Ok(paginate(settlements, page))
    }

    async fn of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError> {
        let mut settlements: Vec<Settlement> = self
            .state()
            .settlements
            .iter()
            .filter(|settlement| {
                settlement.company_id() == company_id
                    && settlement.title_id() == title_id
                    && !settlement.is_removed()
            })
            .cloned()
            .collect();
        settlements.sort_by_key(|settlement| {
            (
                settlement.settled_on(),
                settlement.created_at(),
                settlement.id(),
            )
        });
        Ok(settlements)
    }
}
