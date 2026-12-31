use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::purchase_withholding_repository::{
    Guide, GuideFilter,
};
use crate::application::usecases::Repositories;
use crate::enterprise::value_objects::period::DatePeriod;

pub struct ListGuidesRequest {
    /// Dates of the first and of the last competence month.
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub tax_id: Option<Uuid>,
}

pub struct ListGuidesResponse {
    pub data: Vec<Guide>,
    /// What the guides withheld less what reversals took from them.
    pub in_force: i64,
    pub paid: i64,
    pub open: i64,
    /// The guides that reversals emptied.
    pub reversed_count: i64,
}

pub struct ListGuidesUseCase {
    repositories: Repositories,
}

impl ListGuidesUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListGuidesRequest,
    ) -> Result<ListGuidesResponse, UseCaseError> {
        actor.require("purchase:read")?;
        actor.require("title:read")?;
        let guides = self
            .repositories
            .purchase_withholdings
            .guides(
                actor.company_id(),
                &GuideFilter {
                    period: DatePeriod::new(Some(request.from), Some(request.to))?,
                    tax_id: request.tax_id,
                    title_ids: None,
                },
            )
            .await?;
        Ok(ListGuidesResponse {
            in_force: guides.iter().map(Guide::in_force).sum(),
            paid: guides.iter().map(Guide::paid).sum(),
            open: guides.iter().map(Guide::open).sum(),
            reversed_count: guides
                .iter()
                .filter(|guide| guide.status() == "reversed")
                .count() as i64,
            data: guides,
        })
    }
}
