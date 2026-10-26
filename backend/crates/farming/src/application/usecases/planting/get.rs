use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::PlantingDeps;
use crate::application::usecases::PlantingDetails;

pub struct GetPlantingRequest {
    pub id: Uuid,
}

pub struct GetPlantingResponse {
    pub data: PlantingDetails,
}

pub struct GetPlantingUseCase {
    deps: PlantingDeps,
}

impl GetPlantingUseCase {
    pub fn new(deps: PlantingDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPlantingRequest,
    ) -> Result<GetPlantingResponse, UseCaseError> {
        actor.require("field:read")?;

        let planting = self
            .deps
            .plantings
            .find(actor.company_id(), request.id)
            .await?
            .filter(|planting| !planting.is_removed())
            .ok_or(UseCaseError::NotFound("planting"))?;

        Ok(GetPlantingResponse {
            data: self.deps.one(actor.company_id(), planting).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn a_safra_inventory_no_longer_finds_has_no_name() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let soybean = world.soybean();
        let planting = world.planting(&field, &soybean);
        world.harvests.forget(soybean.id);
        let usecase = GetPlantingUseCase::new(world.planting_deps());

        let found = usecase
            .handle(
                &world.member(&["field:read"]),
                GetPlantingRequest { id: planting.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(found.harvest, None);
        assert_eq!(found.planting.harvest_id(), soybean.id);
        assert!(matches!(
            usecase
                .handle(&world.stranger(), GetPlantingRequest { id: planting.id() })
                .await,
            Err(UseCaseError::NotFound("planting"))
        ));
    }
}
