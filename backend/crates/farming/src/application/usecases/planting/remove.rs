use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PlantingDeps, planting_state};
use crate::application::usecases::PlantingDetails;

pub struct RemovePlantingRequest {
    pub id: Uuid,
}

pub struct RemovePlantingResponse {
    pub data: PlantingDetails,
}

pub struct RemovePlantingUseCase {
    deps: PlantingDeps,
}

impl RemovePlantingUseCase {
    pub fn new(deps: PlantingDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePlantingRequest,
    ) -> Result<RemovePlantingResponse, UseCaseError> {
        actor.require("field:delete")?;

        let before = self
            .deps
            .plantings
            .find(actor.company_id(), request.id)
            .await?
            .filter(|planting| !planting.is_removed())
            .ok_or(UseCaseError::NotFound("planting"))?;
        self.deps.require_unused(&before).await?;
        let mut planting = before.clone();
        planting.remove(Utc::now());

        let action =
            ActionPerformed::new(actor, "farming.planting.remove", "planting", planting.id())
                .before(planting_state(&before))
                .after(planting_state(&planting));
        self.deps.plantings.save(&planting, &action).await?;

        Ok(RemovePlantingResponse {
            data: self.deps.one(actor.company_id(), planting).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn removes_a_planting_and_frees_the_field_in_that_safra() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let usecase = RemovePlantingUseCase::new(world.planting_deps());

        let removed = usecase
            .handle(
                &world.member(&["field:delete"]),
                RemovePlantingRequest { id: planting.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.planting.is_removed());
        assert!(world.store.planting(planting.id()).unwrap().is_removed());
        assert_eq!(world.store.actions()[0].action, "farming.planting.remove");
        assert!(matches!(
            usecase
                .handle(&world.owner(), RemovePlantingRequest { id: planting.id() })
                .await,
            Err(UseCaseError::NotFound("planting"))
        ));
    }

    #[tokio::test]
    async fn a_planting_with_finance_expenses_is_in_use() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        world
            .finance
            .add(world.company_id, planting.id(), 1_200_000);

        match RemovePlantingUseCase::new(world.planting_deps())
            .handle(&world.owner(), RemovePlantingRequest { id: planting.id() })
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "planting_in_use");
                assert_eq!(
                    message,
                    "O plantio já tem aplicações, colheitas ou despesas e não pode ser removido."
                );
            }
            other => panic!("expected planting_in_use, got {:?}", other.err()),
        }
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn needs_field_delete() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());

        assert!(matches!(
            RemovePlantingUseCase::new(world.planting_deps())
                .handle(
                    &world.member(&["field:update"]),
                    RemovePlantingRequest { id: planting.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("field:delete"))
        ));
    }

    #[tokio::test]
    async fn another_companys_planting_is_not_found() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());

        let result = RemovePlantingUseCase::new(world.planting_deps())
            .handle(
                &world.stranger(),
                RemovePlantingRequest { id: planting.id() },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("planting"))));
        assert!(!world.store.planting(planting.id()).unwrap().is_removed());
        assert!(world.store.actions().is_empty());
    }
}
