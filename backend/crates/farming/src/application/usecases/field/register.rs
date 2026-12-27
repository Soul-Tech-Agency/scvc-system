use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{field_state, name_in_use, require_active_property};
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{FieldDetails, field_details};
use crate::enterprise::entities::field::Field;

pub struct RegisterFieldRequest {
    pub property_id: Option<Uuid>,
    pub name: String,
    pub area_m2: i64,
}

pub struct RegisterFieldResponse {
    pub data: FieldDetails,
}

pub struct RegisterFieldUseCase {
    property_repository: Arc<dyn PropertyRepository>,
    field_repository: Arc<dyn FieldRepository>,
}

impl RegisterFieldUseCase {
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
        request: RegisterFieldRequest,
    ) -> Result<RegisterFieldResponse, UseCaseError> {
        actor.require("field:create")?;

        let field = Field::new(
            actor.company_id(),
            request.property_id,
            &request.name,
            request.area_m2,
        )?;
        require_active_property(
            self.property_repository.as_ref(),
            actor.company_id(),
            field.property_id(),
        )
        .await?;
        if self
            .field_repository
            .name_taken(actor.company_id(), field.property_id(), field.name(), None)
            .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(actor, "farming.field.register", "field", field.id())
            .after(field_state(&field));
        self.field_repository.register(&field, &action).await?;

        let mut details = field_details(
            self.property_repository.as_ref(),
            actor.company_id(),
            vec![field],
        )
        .await?;
        Ok(RegisterFieldResponse {
            data: details.remove(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> RegisterFieldUseCase {
        RegisterFieldUseCase::new(world.store.clone(), world.store.clone())
    }

    fn request(property_id: Option<Uuid>, name: &str, area_m2: i64) -> RegisterFieldRequest {
        RegisterFieldRequest {
            property_id,
            name: name.to_string(),
            area_m2,
        }
    }

    #[tokio::test]
    async fn registers_talhao_a_in_parauna_with_its_area_in_square_meters() {
        let world = World::new();
        let parauna = world.property("Paraúna");

        let details = usecase(&world)
            .handle(
                &world.member(&["field:create"]),
                request(Some(parauna.id()), "Talhão A", 2_420_000),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(details.field.area_m2(), 2_420_000);
        assert_eq!(details.property_name.as_deref(), Some("Paraúna"));
        assert_eq!(world.store.field(details.field.id()), Some(details.field));
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "farming.field.register");
        assert_eq!(action.after.as_ref().unwrap()["area_m2"], 2_420_000);
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn the_name_is_unique_within_the_property_or_among_those_without_one() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let zebu = world.property("Zebu");
        world.field(Some(&parauna), "Talhão A", 10_000);
        world.field(None, "Talhão B", 10_000);

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    request(Some(parauna.id()), "Talhão A", 10_000)
                )
                .await,
            Err(UseCaseError::Conflict {
                code: "field_name_in_use",
                ..
            })
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), request(None, "Talhão B", 10_000))
                .await,
            Err(UseCaseError::Conflict {
                code: "field_name_in_use",
                ..
            })
        ));
        for property_id in [Some(zebu.id()), None] {
            assert!(
                usecase(&world)
                    .handle(&world.owner(), request(property_id, "Talhão A", 10_000))
                    .await
                    .is_ok()
            );
        }
    }

    #[tokio::test]
    async fn a_name_that_differs_only_by_case_is_in_use() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        world.field(Some(&parauna), "Talhão A", 10_000);
        world.field(None, "Talhão B", 10_000);

        for (property_id, name) in [
            (Some(parauna.id()), "talhão a"),
            (Some(parauna.id()), "TALHÃO A"),
            (Some(parauna.id()), " Talhão a "),
            (None, "talhão b"),
        ] {
            assert!(
                matches!(
                    usecase(&world)
                        .handle(&world.owner(), request(property_id, name, 10_000))
                        .await,
                    Err(UseCaseError::Conflict {
                        code: "field_name_in_use",
                        ..
                    })
                ),
                "{name}"
            );
        }
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_same_letters_are_accepted_elsewhere_after_a_removal_and_with_another_spelling() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let zebu = world.property("Zebu");
        world.field(Some(&parauna), "Talhão A", 10_000);
        world.removed_field(Some(&parauna), "Talhão C");

        for (property_id, name) in [
            (Some(zebu.id()), "talhão a"),
            (None, "talhão a"),
            (Some(parauna.id()), "talhão c"),
            (Some(parauna.id()), "Talhao A"),
            (Some(parauna.id()), "Talhão  A"),
        ] {
            let details = usecase(&world)
                .handle(&world.owner(), request(property_id, name, 10_000))
                .await
                .unwrap()
                .data;
            assert_eq!(details.field.name(), name);
        }
        assert!(
            usecase(&world)
                .handle(&world.stranger(), request(None, "TALHÃO A", 10_000))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn an_area_of_zero_or_below_or_a_bad_name_is_invalid() {
        let world = World::new();

        for (request, expected) in [
            (request(None, "Talhão A", 0), "area_m2"),
            (request(None, "Talhão A", -5), "area_m2"),
            (request(None, "", 10_000), "name"),
            (request(None, "Talhão\u{7}", 10_000), "name"),
            (request(None, &"a".repeat(201), 10_000), "name"),
        ] {
            match usecase(&world).handle(&world.owner(), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, expected)
                }
                other => panic!("expected invalid {expected}, got {:?}", other.err()),
            }
        }
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_removed_or_unknown_property_is_not_found() {
        let world = World::new();
        let removed = world.removed_property("Antiga");
        let elsewhere = World::new().property("Outra");

        for property_id in [removed.id(), elsewhere.id()] {
            assert!(matches!(
                usecase(&world)
                    .handle(
                        &world.owner(),
                        request(Some(property_id), "Talhão A", 10_000)
                    )
                    .await,
                Err(UseCaseError::NotFound("property"))
            ));
        }
    }

    #[tokio::test]
    async fn needs_field_create() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(&["field:update"]),
                    request(None, "Talhão A", 1)
                )
                .await,
            Err(UseCaseError::Forbidden("field:create"))
        ));
    }
}
