use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PlantingDeps, planting_state};
use crate::application::usecases::PlantingDetails;

pub struct PurgePlantingRequest {
    pub id: Uuid,
}

pub struct PurgePlantingResponse {
    pub data: PlantingDetails,
}

pub struct PurgePlantingUseCase {
    deps: PlantingDeps,
}

impl PurgePlantingUseCase {
    pub fn new(deps: PlantingDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgePlantingRequest,
    ) -> Result<PurgePlantingResponse, UseCaseError> {
        actor.require_owner()?;

        let planting = self
            .deps
            .plantings
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("planting"))?;
        self.deps.require_unused(&planting).await?;

        let details = self.deps.one(actor.company_id(), planting.clone()).await?;
        let action =
            ActionPerformed::new(actor, "farming.planting.purge", "planting", planting.id())
                .before(planting_state(&planting));
        let mut purged = planting;
        purged.remove(Utc::now());
        self.deps.plantings.purge(&purged, &action).await?;

        Ok(PurgePlantingResponse { data: details })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn the_owner_purges_an_unused_planting_and_one_with_expenses_is_in_use() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let free = world.planting(&field, &world.soybean());
        let used = world.planting(&field, &world.corn_second());
        world.finance.add(world.company_id, used.id(), 100);
        let usecase = PurgePlantingUseCase::new(world.planting_deps());

        usecase
            .handle(&world.owner(), PurgePlantingRequest { id: free.id() })
            .await
            .unwrap();

        assert!(world.store.planting(free.id()).unwrap().is_removed());
        assert_eq!(world.store.actions()[0].action, "farming.planting.purge");
        assert!(matches!(
            usecase
                .handle(&world.owner(), PurgePlantingRequest { id: used.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "planting_in_use",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &world.member(&["field:delete"]),
                    PurgePlantingRequest { id: used.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }
}
