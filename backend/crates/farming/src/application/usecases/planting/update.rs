use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PlantingDeps, planting_state};
use crate::application::usecases::PlantingDetails;

pub struct UpdatePlantingRequest {
    pub id: Uuid,
    pub planted_area_m2: Option<i64>,
    pub planted_on: Option<Option<NaiveDate>>,
    pub cultivar: Option<Option<String>>,
}

pub struct UpdatePlantingResponse {
    pub data: PlantingDetails,
}

pub struct UpdatePlantingUseCase {
    deps: PlantingDeps,
}

impl UpdatePlantingUseCase {
    pub fn new(deps: PlantingDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePlantingRequest,
    ) -> Result<UpdatePlantingResponse, UseCaseError> {
        actor.require("field:update")?;

        let before = self
            .deps
            .plantings
            .find(actor.company_id(), request.id)
            .await?
            .filter(|planting| !planting.is_removed())
            .ok_or(UseCaseError::NotFound("planting"))?;
        let mut planting = before.clone();
        if let Some(planted_area_m2) = request.planted_area_m2 {
            let field = self
                .deps
                .fields
                .find(actor.company_id(), planting.field_id())
                .await?
                .ok_or(UseCaseError::NotFound("field"))?;
            planting.change_planted_area(planted_area_m2, &field)?;
        }
        if let Some(planted_on) = request.planted_on {
            planting.change_planted_on(planted_on);
        }
        if let Some(cultivar) = request.cultivar {
            planting.change_cultivar(cultivar.as_deref())?;
        }

        if planting != before {
            let action =
                ActionPerformed::new(actor, "farming.planting.update", "planting", planting.id())
                    .before(planting_state(&before))
                    .after(planting_state(&planting));
            self.deps.plantings.save(&planting, &action).await?;
        }

        Ok(UpdatePlantingResponse {
            data: self.deps.one(actor.company_id(), planting).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::World;

    fn request(id: Uuid) -> UpdatePlantingRequest {
        UpdatePlantingRequest {
            id,
            planted_area_m2: None,
            planted_on: None,
            cultivar: None,
        }
    }

    #[tokio::test]
    async fn changes_the_area_date_and_cultivar_within_the_fields_area() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 2_420_000);
        let planting = world.planting(&field, &world.soybean());
        let usecase = UpdatePlantingUseCase::new(world.planting_deps());

        let updated = usecase
            .handle(
                &world.member(&["field:update"]),
                UpdatePlantingRequest {
                    planted_area_m2: Some(2_000_000),
                    planted_on: Some(Some("2025-10-15".parse().unwrap())),
                    cultivar: Some(Some("TMG 7063".to_string())),
                    ..request(planting.id())
                },
            )
            .await
            .unwrap()
            .data;
        let too_big = usecase
            .handle(
                &world.owner(),
                UpdatePlantingRequest {
                    planted_area_m2: Some(2_420_001),
                    ..request(planting.id())
                },
            )
            .await;

        assert_eq!(updated.planting.planted_area_m2(), 2_000_000);
        assert_eq!(updated.planting.cultivar(), Some("TMG 7063"));
        let stored = world.store.planting(planting.id()).unwrap();
        assert_eq!(stored.planted_on(), "2025-10-15".parse().ok());
        assert_eq!(stored.version(), 1);
        assert!(matches!(
            too_big,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "planted_area_m2",
                ..
            }))
        ));
        assert_eq!(world.store.actions()[0].action, "farming.planting.update");
    }

    #[tokio::test]
    async fn nothing_changed_writes_nothing_and_clearing_works() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let usecase = UpdatePlantingUseCase::new(world.planting_deps());

        usecase
            .handle(
                &world.owner(),
                UpdatePlantingRequest {
                    planted_area_m2: Some(10_000),
                    cultivar: Some(None),
                    ..request(planting.id())
                },
            )
            .await
            .unwrap();

        assert!(world.store.actions().is_empty());
        assert!(matches!(
            usecase
                .handle(&world.member(&["field:read"]), request(planting.id()))
                .await,
            Err(UseCaseError::Forbidden("field:update"))
        ));
    }

    #[tokio::test]
    async fn another_companys_planting_is_not_found() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());

        let result = UpdatePlantingUseCase::new(world.planting_deps())
            .handle(
                &world.stranger(),
                UpdatePlantingRequest {
                    planted_area_m2: Some(5_000),
                    ..request(planting.id())
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("planting"))));
        assert_eq!(
            world
                .store
                .planting(planting.id())
                .unwrap()
                .planted_area_m2(),
            10_000
        );
        assert!(world.store.actions().is_empty());
    }
}
