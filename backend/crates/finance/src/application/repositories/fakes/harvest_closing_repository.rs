use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::harvest_closing_repository::{
    HarvestClosingFilter, HarvestClosingRepository,
};
use crate::enterprise::entities::harvest_closing::HarvestClosing;

impl FakeFinance {
    fn closings_of(&self, company_id: Uuid, filter: &HarvestClosingFilter) -> Vec<HarvestClosing> {
        let mut closings: Vec<HarvestClosing> = self
            .state()
            .harvest_closings
            .iter()
            .filter(|closing| closing.company_id() == company_id && filter.matches(closing))
            .cloned()
            .collect();
        closings.sort_by_key(|closing| std::cmp::Reverse((closing.closed_at(), closing.id())));
        closings
    }
}

#[async_trait]
impl HarvestClosingRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<HarvestClosing>, RepositoryError> {
        Ok(self
            .state()
            .harvest_closings
            .iter()
            .find(|closing| closing.company_id() == company_id && closing.id() == id)
            .cloned())
    }

    async fn in_force(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Option<HarvestClosing>, RepositoryError> {
        Ok(self
            .of_harvest(company_id, harvest_id)
            .await?
            .into_iter()
            .find(|closing| closing.reopened_at().is_none()))
    }

    async fn of_harvest(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<HarvestClosing>, RepositoryError> {
        Ok(self.closings_of(
            company_id,
            &HarvestClosingFilter {
                harvest_id: Some(harvest_id),
                status: None,
            },
        ))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestClosingFilter,
        page: &PageRequest,
    ) -> Result<Page<HarvestClosing>, RepositoryError> {
        Ok(paginate(self.closings_of(company_id, filter), page))
    }
}
