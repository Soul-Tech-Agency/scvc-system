use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{HarvestRecordDeps, HarvestRecordDetails};

pub struct GetHarvestRecordRequest {
    pub id: Uuid,
}

pub struct GetHarvestRecordResponse {
    pub data: HarvestRecordDetails,
}

pub struct GetHarvestRecordUseCase {
    deps: HarvestRecordDeps,
}

impl GetHarvestRecordUseCase {
    pub fn new(deps: HarvestRecordDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetHarvestRecordRequest,
    ) -> Result<GetHarvestRecordResponse, UseCaseError> {
        actor.require("field_harvest:read")?;

        let record = self.deps.active(actor, request.id).await?;

        Ok(GetHarvestRecordResponse {
            data: self.deps.one(actor.company_id(), record).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn finds_the_companys_colheita_and_needs_field_harvest_read() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let record = world.harvest_record(&planting, 1_000, 900);
        let usecase = GetHarvestRecordUseCase::new(world.harvest_record_deps());
        let request = || GetHarvestRecordRequest { id: record.id() };

        let found = usecase
            .handle(&world.member(&["field_harvest:read"]), request())
            .await
            .unwrap()
            .data;

        assert_eq!(found.record, record);
        assert_eq!(found.field_name.as_deref(), Some("Talhão A"));
        assert!(matches!(
            usecase.handle(&world.stranger(), request()).await,
            Err(UseCaseError::NotFound("harvest_record"))
        ));
        assert!(matches!(
            usecase
                .handle(&world.member(&["field:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("field_harvest:read"))
        ));
    }
}
