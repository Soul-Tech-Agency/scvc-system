use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{field_state, name_in_use, require_active_property};
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{FieldDetails, field_details};

pub struct UpdateFieldRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub property_id: Option<Option<Uuid>>,
    pub area_m2: Option<i64>,
}

pub struct UpdateFieldResponse {
    pub data: FieldDetails,
}

pub struct UpdateFieldUseCase {
    property_repository: Arc<dyn PropertyRepository>,
    field_repository: Arc<dyn FieldRepository>,
}

impl UpdateFieldUseCase {
    pub fn new(
        property_repository: Arc<dyn PropertyRepository>,
        field_repository: Arc<dyn FieldRepository>,
    ) -> Self {
        Self {
            property_repository,
            field_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateFieldRequest,
    ) -> Result<UpdateFieldResponse, UseCaseError> {
        actor.require("field:update")?;

        let before = self
            .field_repository
            .find(actor.company_id(), request.id)
            .await?
            .filter(|field| !field.is_removed())
            .ok_or(UseCaseError::NotFound("field"))?;
        let mut field = before.clone();
        if let Some(name) = request.name.as_deref() {
            field.rename(name)?;
        }
        if let Some(area_m2) = request.area_m2 {
            field.change_area(area_m2)?;
        }
        if let Some(property_id) = request.property_id {
            field.move_to(property_id);
        }

        if field != before {
            if field.property_id() != before.property_id() {
                require_active_property(
                    self.property_repository.as_ref(),
                    actor.company_id(),
                    field.property_id(),
                )
                .await?;
            }
            if (field.property_id(), field.name()) != (before.property_id(), before.name())
                && self
                    .field_repository
                    .name_taken(
                        actor.company_id(),
                        field.property_id(),
                        field.name(),
                        Some(field.id()),
                    )
                    .await?
            {
                return Err(name_in_use());
            }

            let action = ActionPerformed::new(actor, "farming.field.update", "field", field.id())
                .before(field_state(&before))
                .after(field_state(&field));
            self.field_repository.save(&field, &action).await?;
        }

        let mut details = field_details(
            self.property_repository.as_ref(),
            actor.company_id(),
            vec![field],
        )
        .await?;
        Ok(UpdateFieldResponse {
            data: details.remove(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> UpdateFieldUseCase {
        UpdateFieldUseCase::new(world.store.clone(), world.store.clone())
    }

    fn request(id: Uuid) -> UpdateFieldRequest {
        UpdateFieldRequest {
            id,
            name: None,
            property_id: None,
            area_m2: None,
        }
    }

    #[tokio::test]
    async fn changes_the_area_and_moves_out_of_the_property_and_its_plantings_keep_their_area() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let field = world.field(Some(&parauna), "Talhão A", 2_420_000);
        let planting = world.planting(&field, &world.soybean());

        let updated = usecase(&world)
            .handle(
                &world.member(&["field:update"]),
                UpdateFieldRequest {
                    area_m2: Some(1_000_000),
                    property_id: Some(None),
                    ..request(field.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.field.area_m2(), 1_000_000);
        assert_eq!(updated.field.property_id(), None);
        assert_eq!(updated.property_name, None);
        assert_eq!(
            world
                .store
                .planting(planting.id())
                .unwrap()
                .planted_area_m2(),
            2_420_000
        );
        let action = &world.store.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["area_m2"], 2_420_000);
        assert_eq!(action.after.as_ref().unwrap()["area_m2"], 1_000_000);
    }

    #[tokio::test]
    async fn moving_into_a_property_with_that_name_is_a_conflict_and_a_removed_property_is_not_found()
     {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let removed = world.removed_property("Antiga");
        world.field(Some(&parauna), "Talhão A", 10_000);
        let field = world.field(None, "Talhão A", 10_000);

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    UpdateFieldRequest {
                        property_id: Some(Some(parauna.id())),
                        ..request(field.id())
                    }
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "field_name_in_use",
                ..
            })
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    UpdateFieldRequest {
                        property_id: Some(Some(removed.id())),
                        ..request(field.id())
                    }
                )
                .await,
            Err(UseCaseError::NotFound("property"))
        ));
    }

    #[tokio::test]
    async fn a_field_takes_its_own_name_in_another_case() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let field = world.field(Some(&parauna), "talhão a", 10_000);

        let updated = usecase(&world)
            .handle(
                &world.owner(),
                UpdateFieldRequest {
                    name: Some("Talhão A".to_string()),
                    ..request(field.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.field.name(), "Talhão A");
    }

    #[tokio::test]
    async fn a_rename_or_a_move_into_a_name_that_differs_only_by_case_is_a_conflict() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let zebu = world.property("Zebu");
        world.field(Some(&parauna), "Talhão A", 10_000);
        let moved = world.field(Some(&zebu), "talhão a", 10_000);
        let renamed = world.field(Some(&parauna), "Talhão B", 10_000);

        for request in [
            UpdateFieldRequest {
                property_id: Some(Some(parauna.id())),
                ..request(moved.id())
            },
            UpdateFieldRequest {
                name: Some("TALHÃO A".to_string()),
                ..request(renamed.id())
            },
        ] {
            assert!(matches!(
                usecase(&world).handle(&world.owner(), request).await,
                Err(UseCaseError::Conflict {
                    code: "field_name_in_use",
                    ..
                })
            ));
        }
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_pair_that_already_exists_still_changes_its_area() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let upper = world.field(Some(&parauna), "Talhão A", 10_000);
        let lower = world.field(Some(&parauna), "talhão a", 10_000);

        for field in [&upper, &lower] {
            let updated = usecase(&world)
                .handle(
                    &world.owner(),
                    UpdateFieldRequest {
                        name: Some(field.name().to_string()),
                        area_m2: Some(20_000),
                        ..request(field.id())
                    },
                )
                .await
                .unwrap()
                .data;
            assert_eq!(updated.field.name(), field.name());
            assert_eq!(updated.field.area_m2(), 20_000);
        }
    }

    #[tokio::test]
    async fn a_field_in_a_removed_property_keeps_it_and_nothing_changed_writes_nothing() {
        let world = World::new();
        let removed = world.removed_property("Antiga");
        let field = world.field(Some(&removed), "Talhão A", 10_000);

        let renamed = usecase(&world)
            .handle(
                &world.owner(),
                UpdateFieldRequest {
                    name: Some("Talhão A".to_string()),
                    area_m2: Some(10_000),
                    ..request(field.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(renamed.data.property_name.as_deref(), Some("Antiga"));
        assert!(world.store.actions().is_empty());
        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    UpdateFieldRequest {
                        area_m2: Some(0),
                        ..request(field.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "area_m2",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn needs_field_update() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);

        assert!(matches!(
            usecase(&world)
                .handle(&world.member(&["field:read"]), request(field.id()))
                .await,
            Err(UseCaseError::Forbidden("field:update"))
        ));
    }

    #[tokio::test]
    async fn another_companys_field_is_not_found() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);

        let result = usecase(&world)
            .handle(
                &world.stranger(),
                UpdateFieldRequest {
                    area_m2: Some(20_000),
                    ..request(field.id())
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("field"))));
        assert!(world.store.actions().is_empty());
    }
}
