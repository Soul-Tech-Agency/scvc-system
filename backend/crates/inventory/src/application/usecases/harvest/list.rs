use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::register::parse_crop;
use crate::application::repositories::{HarvestFilter, HarvestRepository};
use crate::enterprise::entities::Harvest;

pub(crate) struct ListHarvestsRequest {
    pub(crate) crop: Option<String>,
    pub(crate) date: Option<NaiveDate>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListHarvestsResponse {
    pub(crate) data: Vec<Harvest>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListHarvestsUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl ListHarvestsUseCase {
    pub(crate) fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListHarvestsRequest,
    ) -> Result<ListHarvestsResponse, UseCaseError> {
        actor.require("harvest:read")?;

        let filter = HarvestFilter {
            crop: request.crop.as_deref().map(parse_crop).transpose()?,
            date: request.date,
        };
        let page = self
            .harvest_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListHarvestsResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeInventory;
    use crate::application::usecases::support::owner;
    use crate::enterprise::entities::harvest::tests::{date, soybean_2025};
    use crate::enterprise::value_objects::Crop;

    #[tokio::test]
    async fn filters_by_crop_and_by_a_date_inside_the_period_newest_first() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let soybean = soybean_2025(company_id);
        let corn = Harvest::new(
            company_id,
            "Milho",
            Crop::Corn,
            date("2026-02-01"),
            date("2026-07-31"),
        )
        .unwrap();
        fake.add_harvest(soybean.clone());
        fake.add_harvest(corn.clone());
        let usecase = ListHarvestsUseCase::new(fake.clone());
        let page = || PageRequest::new(None, None).unwrap();

        let all = usecase
            .handle(
                &owner(company_id),
                ListHarvestsRequest {
                    crop: None,
                    date: None,
                    page: page(),
                },
            )
            .await
            .unwrap();
        let by_date = usecase
            .handle(
                &owner(company_id),
                ListHarvestsRequest {
                    crop: None,
                    date: Some(date("2026-06-01")),
                    page: page(),
                },
            )
            .await
            .unwrap();
        let by_crop = usecase
            .handle(
                &owner(company_id),
                ListHarvestsRequest {
                    crop: Some("soybean".into()),
                    date: None,
                    page: page(),
                },
            )
            .await
            .unwrap();

        assert_eq!(
            all.data.iter().map(Harvest::id).collect::<Vec<_>>(),
            vec![corn.id(), soybean.id()]
        );
        assert_eq!(by_date.data, vec![corn]);
        assert_eq!(by_crop.data, vec![soybean]);
    }
}
