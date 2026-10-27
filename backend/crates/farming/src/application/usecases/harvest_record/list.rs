use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{HarvestRecordDeps, HarvestRecordDetails};
use crate::application::repositories::traits::harvest_record_repository::HarvestRecordFilter;
use crate::application::usecases::page_request;
use crate::enterprise::value_objects::text::TICKET_CODE;

pub struct ListHarvestRecordsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub planting_id: Option<Uuid>,
    pub field_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub property_id: Option<Uuid>,
    pub destination_id: Option<Uuid>,
    pub ticket_code: Option<String>,
    pub harvested_from: Option<NaiveDate>,
    pub harvested_to: Option<NaiveDate>,
}

pub struct ListHarvestRecordsResponse {
    pub data: Vec<HarvestRecordDetails>,
    pub meta: PageMeta,
}

pub struct ListHarvestRecordsUseCase {
    deps: HarvestRecordDeps,
}

impl ListHarvestRecordsUseCase {
    pub fn new(deps: HarvestRecordDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListHarvestRecordsRequest,
    ) -> Result<ListHarvestRecordsResponse, UseCaseError> {
        actor.require("field_harvest:read")?;
        let page = page_request(request.page, request.per_page)?;
        if let (Some(from), Some(to)) = (request.harvested_from, request.harvested_to)
            && to < from
        {
            return Err(DomainError::Invalid {
                field: "harvested_to",
                message: "A data final não pode ser antes da inicial.".to_string(),
            }
            .into());
        }
        let filter = HarvestRecordFilter {
            planting_id: request.planting_id,
            field_id: request.field_id,
            harvest_id: request.harvest_id,
            property_id: request.property_id,
            destination_id: request.destination_id,
            ticket_code: TICKET_CODE.optional(request.ticket_code.as_deref())?,
            harvested_from: request.harvested_from,
            harvested_to: request.harvested_to,
        };

        let found = self
            .deps
            .harvest_records
            .list(actor.company_id(), &filter, &page)
            .await?;

        Ok(ListHarvestRecordsResponse {
            data: self.deps.details(actor.company_id(), found.items).await?,
            meta: PageMeta::new(&page, found.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn request() -> ListHarvestRecordsRequest {
        ListHarvestRecordsRequest {
            page: None,
            per_page: None,
            planting_id: None,
            field_id: None,
            harvest_id: None,
            property_id: None,
            destination_id: None,
            ticket_code: None,
            harvested_from: None,
            harvested_to: None,
        }
    }

    #[tokio::test]
    async fn lists_the_companys_colheitas_not_removed_with_the_filters() {
        let world = World::new();
        let a = world.field(None, "Talhão A", 10_000);
        let b = world.field(None, "Talhão B", 10_000);
        let soybean = world.soybean();
        let of_a = world.planting(&a, &soybean);
        let of_b = world.planting(&b, &soybean);
        let first = world.harvest_record(&of_a, 1_000, 900);
        let second = world.harvest_record(&of_a, 2_000, 1_900);
        let other = world.harvest_record(&of_b, 3_000, 2_900);
        let mut removed = world.harvest_record(&of_b, 4_000, 3_900);
        removed.remove(chrono::Utc::now());
        world.store.replace_harvest_record(&removed);
        let elsewhere = World::new();
        let far = elsewhere.planting(
            &elsewhere.field(None, "Outro", 10_000),
            &elsewhere.soybean(),
        );
        elsewhere.harvest_record(&far, 1, 1);
        let usecase = ListHarvestRecordsUseCase::new(world.harvest_record_deps());
        let ids = |response: ListHarvestRecordsResponse| -> Vec<Uuid> {
            response
                .data
                .iter()
                .map(|details| details.record.id())
                .collect()
        };

        let all = usecase.handle(&world.owner(), request()).await.unwrap();
        let only_a = usecase
            .handle(
                &world.member(&["field_harvest:read"]),
                ListHarvestRecordsRequest {
                    field_id: Some(a.id()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(all.meta.total, 3);
        assert_eq!(ids(all), [other.id(), second.id(), first.id()]);
        assert_eq!(ids(only_a), [second.id(), first.id()]);
        assert!(matches!(
            usecase
                .handle(&world.member(&["field:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("field_harvest:read"))
        ));
    }
}
