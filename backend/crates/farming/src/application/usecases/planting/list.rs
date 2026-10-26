use std::cmp::Reverse;

use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::PlantingDeps;
use crate::application::repositories::traits::planting_repository::PlantingFilter;
use crate::application::usecases::{PlantingDetails, page_request};

pub struct ListPlantingsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub field_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub property_id: Option<Uuid>,
}

pub struct ListPlantingsResponse {
    pub data: Vec<PlantingDetails>,
    pub meta: PageMeta,
}

pub struct ListPlantingsUseCase {
    deps: PlantingDeps,
}

impl ListPlantingsUseCase {
    pub fn new(deps: PlantingDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPlantingsRequest,
    ) -> Result<ListPlantingsResponse, UseCaseError> {
        actor.require("field:read")?;
        let page = page_request(request.page, request.per_page)?;
        let filter = PlantingFilter {
            field_id: request.field_id,
            harvest_id: request.harvest_id,
            property_id: request.property_id,
        };

        let plantings = self
            .deps
            .plantings
            .list(actor.company_id(), &filter)
            .await?;
        let mut details = self.deps.details(actor.company_id(), plantings).await?;
        details.sort_by(|a, b| {
            let key = |details: &PlantingDetails| {
                (
                    Reverse(details.harvest.as_ref().map(|harvest| harvest.starts_on)),
                    details.field_name.clone(),
                    details.planting.id(),
                )
            };
            key(a).cmp(&key(b))
        });
        let total = details.len() as i64;
        let data = details
            .into_iter()
            .skip(usize::try_from(page.offset()).unwrap_or(usize::MAX))
            .take(usize::try_from(page.limit()).unwrap_or(0))
            .collect();

        Ok(ListPlantingsResponse {
            data,
            meta: PageMeta::new(&page, total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn request() -> ListPlantingsRequest {
        ListPlantingsRequest {
            page: None,
            per_page: None,
            field_id: None,
            harvest_id: None,
            property_id: None,
        }
    }

    fn names(response: &ListPlantingsResponse) -> Vec<(String, String)> {
        response
            .data
            .iter()
            .map(|details| {
                (
                    details.harvest.as_ref().unwrap().name.clone(),
                    details.field_name.clone().unwrap(),
                )
            })
            .collect()
    }

    #[tokio::test]
    async fn lists_by_the_safras_start_newest_first_then_the_fields_name_and_filters() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let a = world.field(Some(&parauna), "Talhão A", 10_000);
        let b = world.field(None, "Talhão B", 10_000);
        let soybean = world.soybean();
        let corn = world.corn_second();
        world.planting(&b, &soybean);
        world.planting(&a, &soybean);
        world.planting(&a, &corn);
        let other = World::new();
        other.planting(&other.field(None, "Outro", 10_000), &other.soybean());
        let usecase = ListPlantingsUseCase::new(world.planting_deps());

        let all = usecase.handle(&world.owner(), request()).await.unwrap();
        let of_a = usecase
            .handle(
                &world.owner(),
                ListPlantingsRequest {
                    field_id: Some(a.id()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let of_soybean = usecase
            .handle(
                &world.owner(),
                ListPlantingsRequest {
                    harvest_id: Some(soybean.id),
                    ..request()
                },
            )
            .await
            .unwrap();
        let of_parauna = usecase
            .handle(
                &world.owner(),
                ListPlantingsRequest {
                    property_id: Some(parauna.id()),
                    per_page: Some(1),
                    page: Some(2),
                    ..request()
                },
            )
            .await
            .unwrap();

        let pair = |harvest: &str, field: &str| (harvest.to_string(), field.to_string());
        assert_eq!(
            names(&all),
            [
                pair("Milho safrinha 2026", "Talhão A"),
                pair("Soja 2025/26", "Talhão A"),
                pair("Soja 2025/26", "Talhão B"),
            ]
        );
        assert_eq!(names(&of_a).len(), 2);
        assert_eq!(names(&of_soybean).len(), 2);
        assert_eq!(names(&of_parauna), [pair("Soja 2025/26", "Talhão A")]);
        assert_eq!(of_parauna.meta.total, 2);
    }
}
