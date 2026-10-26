use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PlantingDeps, planting_state};
use crate::application::usecases::PlantingDetails;
use crate::enterprise::entities::planting::{NewPlanting, Planting};

pub struct RegisterPlantingRequest {
    pub field_id: Uuid,
    pub harvest_id: Uuid,
    pub planted_area_m2: Option<i64>,
    pub planted_on: Option<NaiveDate>,
    pub cultivar: Option<String>,
}

pub struct RegisterPlantingResponse {
    pub data: PlantingDetails,
}

pub struct RegisterPlantingUseCase {
    deps: PlantingDeps,
}

impl RegisterPlantingUseCase {
    pub fn new(deps: PlantingDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPlantingRequest,
    ) -> Result<RegisterPlantingResponse, UseCaseError> {
        actor.require("field:create")?;

        let field = self
            .deps
            .fields
            .find(actor.company_id(), request.field_id)
            .await?
            .ok_or(UseCaseError::NotFound("field"))?;
        let planting = Planting::new(NewPlanting {
            field: &field,
            harvest_id: request.harvest_id,
            planted_area_m2: request.planted_area_m2,
            planted_on: request.planted_on,
            cultivar: request.cultivar.as_deref(),
        })?;
        if self
            .deps
            .harvests
            .find(actor.company_id(), &[request.harvest_id])
            .await?
            .is_empty()
        {
            return Err(UseCaseError::NotFound("harvest"));
        }
        if self
            .deps
            .plantings
            .exists(actor.company_id(), field.id(), request.harvest_id)
            .await?
        {
            return Err(UseCaseError::Conflict {
                code: "planting_exists",
                message: "O talhão já tem plantio nesta safra.".to_string(),
            });
        }

        let action = ActionPerformed::new(
            actor,
            "farming.planting.register",
            "planting",
            planting.id(),
        )
        .after(planting_state(&planting));
        self.deps.plantings.register(&planting, &action).await?;

        Ok(RegisterPlantingResponse {
            data: self.deps.one(actor.company_id(), planting).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> RegisterPlantingUseCase {
        RegisterPlantingUseCase::new(world.planting_deps())
    }

    fn request(field_id: Uuid, harvest_id: Uuid) -> RegisterPlantingRequest {
        RegisterPlantingRequest {
            field_id,
            harvest_id,
            planted_area_m2: None,
            planted_on: None,
            cultivar: None,
        }
    }

    #[tokio::test]
    async fn talhao_a_gets_soja_and_milho_safrinha_each_with_its_crop_and_type() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let field = world.field(Some(&parauna), "Talhão A", 2_420_000);
        let soybean = world.soybean();
        let corn = world.corn_second();

        let soja = usecase(&world)
            .handle(
                &world.member(&["field:create"]),
                request(field.id(), soybean.id),
            )
            .await
            .unwrap()
            .data;
        let milho = usecase(&world)
            .handle(
                &world.owner(),
                RegisterPlantingRequest {
                    planted_area_m2: Some(1_210_000),
                    planted_on: Some("2026-02-10".parse().unwrap()),
                    cultivar: Some("DKB 255".to_string()),
                    ..request(field.id(), corn.id)
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(soja.planting.planted_area_m2(), 2_420_000);
        assert_eq!(soja.field_name.as_deref(), Some("Talhão A"));
        assert_eq!(soja.property_name.as_deref(), Some("Paraúna"));
        assert_eq!(soja.harvest.as_ref().unwrap().crop, "soybean");
        assert_eq!(soja.harvest.as_ref().unwrap().season, None);
        assert_eq!(milho.planting.planted_area_m2(), 1_210_000);
        assert_eq!(milho.planting.cultivar(), Some("DKB 255"));
        assert_eq!(
            milho.harvest.as_ref().unwrap().season.as_deref(),
            Some("second")
        );
        let actions = world.store.actions();
        assert_eq!(actions[0].action, "farming.planting.register");
        assert_eq!(
            actions[0].after.as_ref().unwrap()["planted_area_m2"],
            2_420_000
        );
    }

    #[tokio::test]
    async fn a_planted_area_above_the_fields_is_invalid() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 2_420_000);
        let soybean = world.soybean();

        match usecase(&world)
            .handle(
                &world.owner(),
                RegisterPlantingRequest {
                    planted_area_m2: Some(2_420_001),
                    ..request(field.id(), soybean.id)
                },
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                assert_eq!(field, "planted_area_m2");
                assert_eq!(
                    message,
                    "A área plantada não pode passar da área do talhão."
                );
            }
            other => panic!("expected an invalid area, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn a_second_planting_of_the_field_in_the_safra_is_a_conflict() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let soybean = world.soybean();
        world.planting(&field, &soybean);

        match usecase(&world)
            .handle(&world.owner(), request(field.id(), soybean.id))
            .await
        {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "planting_exists");
                assert_eq!(message, "O talhão já tem plantio nesta safra.");
            }
            other => panic!("expected a conflict, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn a_removed_field_takes_no_planting_and_unknown_references_are_not_found() {
        let world = World::new();
        let removed = world.removed_field(None, "Talhão Z");
        let field = world.field(None, "Talhão A", 10_000);
        let soybean = world.soybean();
        let elsewhere = World::new().soybean();

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), request(removed.id(), soybean.id))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "field_removed",
                ..
            }))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), request(field.id(), elsewhere.id))
                .await,
            Err(UseCaseError::NotFound("harvest"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&world.stranger(), request(field.id(), soybean.id))
                .await,
            Err(UseCaseError::NotFound("field"))
        ));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn needs_field_create() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(&["field:read"]),
                    request(field.id(), world.soybean().id)
                )
                .await,
            Err(UseCaseError::Forbidden("field:create"))
        ));
    }
}
