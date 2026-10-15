use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::harvest_repository::{
    HarvestFilter, HarvestRepository,
};
use crate::enterprise::entities::harvest::Harvest;
use crate::enterprise::value_objects::crop::Crop;

pub struct ListHarvestsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub crop: Option<String>,
    pub date: Option<NaiveDate>,
}

pub struct ListHarvestsResponse {
    pub data: Vec<Harvest>,
    pub meta: PageMeta,
}

pub struct ListHarvestsUseCase {
    harvest_repository: Arc<dyn HarvestRepository>,
}

impl ListHarvestsUseCase {
    pub fn new(harvest_repository: Arc<dyn HarvestRepository>) -> Self {
        Self { harvest_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListHarvestsRequest,
    ) -> Result<ListHarvestsResponse, UseCaseError> {
        actor.require("harvest:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = HarvestFilter {
            crop: request
                .crop
                .as_deref()
                .filter(|crop| !crop.is_empty())
                .map(str::parse::<Crop>)
                .transpose()?,
            date: request.date,
        };

        let harvests = self
            .harvest_repository
            .list(actor.company_id(), &filter, &page)
            .await?;

        Ok(ListHarvestsResponse {
            data: harvests.items,
            meta: PageMeta::new(&page, harvests.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::usecases::fixtures::{date, harvest, member};

    fn request(crop: Option<&str>, on: Option<&str>) -> ListHarvestsRequest {
        ListHarvestsRequest {
            page: None,
            per_page: None,
            crop: crop.map(str::to_string),
            date: on.map(date),
        }
    }

    async fn names(request: ListHarvestsRequest) -> Vec<String> {
        let company_id = Uuid::now_v7();
        let mut removed = harvest(
            company_id,
            "Removida",
            Crop::Wheat,
            "2026-05-01",
            "2026-09-30",
        );
        removed.remove();
        let repository = Arc::new(FakeHarvestRepository::with(vec![
            harvest(
                company_id,
                "Soja 2024/25",
                Crop::Soybean,
                "2024-09-01",
                "2025-04-30",
            ),
            harvest(
                company_id,
                "Soja 2025/26",
                Crop::Soybean,
                "2025-09-01",
                "2026-04-30",
            ),
            harvest(
                company_id,
                "Milho 2026",
                Crop::Corn,
                "2026-01-01",
                "2026-07-31",
            ),
            removed,
            harvest(
                Uuid::now_v7(),
                "Outra",
                Crop::Corn,
                "2026-01-01",
                "2026-07-31",
            ),
        ]));
        ListHarvestsUseCase::new(repository)
            .handle(&member(company_id, &["harvest:read"]), request)
            .await
            .unwrap()
            .data
            .iter()
            .map(|harvest| harvest.name().to_string())
            .collect()
    }

    #[tokio::test]
    async fn lists_the_active_harvests_latest_start_first() {
        assert_eq!(
            names(request(None, None)).await,
            ["Milho 2026", "Soja 2025/26", "Soja 2024/25"]
        );
    }

    #[tokio::test]
    async fn filters_by_crop() {
        assert_eq!(
            names(request(Some("soybean"), None)).await,
            ["Soja 2025/26", "Soja 2024/25"]
        );
    }

    #[tokio::test]
    async fn filters_by_a_date_the_period_contains() {
        assert_eq!(
            names(request(None, Some("2026-02-15"))).await,
            ["Milho 2026", "Soja 2025/26"]
        );
        assert_eq!(
            names(request(None, Some("2025-04-30"))).await,
            ["Soja 2024/25"]
        );
    }

    #[tokio::test]
    async fn rejects_an_unknown_crop() {
        assert!(matches!(
            ListHarvestsUseCase::new(Arc::new(FakeHarvestRepository::default()))
                .handle(
                    &member(Uuid::now_v7(), &["harvest:read"]),
                    request(Some("soja"), None)
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "crop",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_harvest_read() {
        assert!(matches!(
            ListHarvestsUseCase::new(Arc::new(FakeHarvestRepository::default()))
                .handle(&member(Uuid::now_v7(), &[]), request(None, None))
                .await,
            Err(UseCaseError::Forbidden("harvest:read"))
        ));
    }
}
