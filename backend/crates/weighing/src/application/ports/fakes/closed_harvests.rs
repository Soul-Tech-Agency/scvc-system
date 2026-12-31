use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::closed_harvests::{ClosedHarvests, HarvestRef};

#[derive(Default)]
pub struct FakeClosedHarvests {
    closed: Vec<(Uuid, Uuid, NaiveDate, NaiveDate, HarvestRef)>,
    counted: Vec<(Uuid, Uuid, HarvestRef)>,
}

impl FakeClosedHarvests {
    pub fn with(
        mut self,
        company_id: Uuid,
        product_id: Uuid,
        period: (NaiveDate, NaiveDate),
        harvest: HarvestRef,
    ) -> Self {
        self.closed
            .push((company_id, product_id, period.0, period.1, harvest));
        self
    }

    pub fn counted(mut self, company_id: Uuid, ticket_id: Uuid, harvest: HarvestRef) -> Self {
        self.counted.push((company_id, ticket_id, harvest));
        self
    }
}

#[async_trait]
impl ClosedHarvests for FakeClosedHarvests {
    async fn closed(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        on: NaiveDate,
    ) -> Result<Option<HarvestRef>, UseCaseError> {
        Ok(self
            .closed
            .iter()
            .find(|(company, product, starts_on, ends_on, harvest)| {
                *company == company_id
                    && match harvest_id {
                        Some(id) => harvest.id == id,
                        None => *product == product_id && *starts_on <= on && on <= *ends_on,
                    }
            })
            .map(|(_, _, _, _, harvest)| harvest.clone()))
    }

    async fn counting(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<HarvestRef>, UseCaseError> {
        Ok(self
            .counted
            .iter()
            .find(|(company, ticket, _)| *company == company_id && *ticket == ticket_id)
            .map(|(_, _, harvest)| harvest.clone()))
    }
}
