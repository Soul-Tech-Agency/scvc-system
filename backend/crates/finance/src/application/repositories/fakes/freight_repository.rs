use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::freight_repository::{
    FreightFilter, FreightRepository,
};
use crate::enterprise::entities::freight::Freight;
use crate::enterprise::value_objects::calendar::date_of;

#[async_trait]
impl FreightRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Freight>, RepositoryError> {
        Ok(self
            .state()
            .freights
            .iter()
            .find(|freight| {
                freight.company_id() == company_id && freight.id() == id && !freight.is_removed()
            })
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &FreightFilter,
        page: &PageRequest,
    ) -> Result<Page<Freight>, RepositoryError> {
        let mut freights: Vec<Freight> = self
            .state()
            .freights
            .iter()
            .filter(|freight| freight.company_id() == company_id && !freight.is_removed())
            .filter(|freight| {
                filter
                    .ticket_id
                    .is_none_or(|id| freight.ticket_id() == Some(id))
                    && filter
                        .carrier_id
                        .is_none_or(|id| freight.carrier_id() == id)
                    && filter
                        .company_pays
                        .is_none_or(|pays| freight.company_pays() == pays)
                    && filter.period.contains(date_of(freight.created_at()))
            })
            .cloned()
            .collect();
        freights.sort_by_key(|freight| std::cmp::Reverse((freight.created_at(), freight.id())));
        Ok(paginate(freights, page))
    }
}
