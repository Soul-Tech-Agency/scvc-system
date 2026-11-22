use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, parse_ids};

use super::register::parse_crop;
use crate::application::repositories::{HarvestFilter, HarvestRepository};
use crate::enterprise::entities::Harvest;

pub(crate) struct ListHarvestsRequest {
    pub(crate) crop: Option<String>,
    pub(crate) date: Option<NaiveDate>,
    pub(crate) ids: Option<String>,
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
            ids: parse_ids(request.ids.as_deref())?,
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
    use crate::application::usecases::support::{invalid_field, owner};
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
                    ids: None,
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
                    ids: None,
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
                    ids: None,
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

    #[tokio::test]
    async fn ids_returns_those_harvests_removed_or_not() {
        let fake = FakeInventory::new();
        let company_id = Uuid::now_v7();
        let kept = soybean_2025(company_id);
        let mut removed = Harvest::new(
            company_id,
            "Milho",
            Crop::Corn,
            date("2026-02-01"),
            date("2026-07-31"),
        )
        .unwrap();
        removed.remove(chrono::Utc::now());
        let other = soybean_2025(Uuid::now_v7());
        fake.add_harvest(kept.clone());
        fake.add_harvest(removed.clone());
        fake.add_harvest(other.clone());
        let usecase = ListHarvestsUseCase::new(fake.clone());
        let request = |ids: Option<String>| ListHarvestsRequest {
            crop: None,
            date: None,
            ids,
            page: PageRequest::new(None, None).unwrap(),
        };

        let all = usecase
            .handle(&owner(company_id), request(None))
            .await
            .unwrap();
        let by_ids = usecase
            .handle(
                &owner(company_id),
                request(Some(format!(
                    "{},{},{}",
                    kept.id(),
                    removed.id(),
                    other.id()
                ))),
            )
            .await
            .unwrap();
        let bad = usecase
            .handle(&owner(company_id), request(Some("x".into())))
            .await;

        assert_eq!(all.data, vec![kept.clone()]);
        assert_eq!(by_ids.data, vec![removed, kept]);
        assert_eq!(invalid_field(&bad), Some("ids"));
    }
}
