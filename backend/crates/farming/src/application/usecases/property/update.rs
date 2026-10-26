use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{name_in_use, property_state};
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::property::Property;

pub struct UpdatePropertyRequest {
    pub id: Uuid,
    pub name: Option<String>,
}

pub struct UpdatePropertyResponse {
    pub data: Property,
}

pub struct UpdatePropertyUseCase {
    property_repository: Arc<dyn PropertyRepository>,
}

impl UpdatePropertyUseCase {
    pub fn new(property_repository: Arc<dyn PropertyRepository>) -> Self {
        Self {
            property_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePropertyRequest,
    ) -> Result<UpdatePropertyResponse, UseCaseError> {
        actor.require("field:update")?;

        let before = self
            .property_repository
            .find(actor.company_id(), request.id)
            .await?
            .filter(|property| !property.is_removed())
            .ok_or(UseCaseError::NotFound("property"))?;
        let mut property = before.clone();
        if let Some(name) = request.name.as_deref() {
            property.rename(name)?;
        }
        if property == before {
            return Ok(UpdatePropertyResponse { data: property });
        }
        if self
            .property_repository
            .name_taken(actor.company_id(), property.name(), Some(property.id()))
            .await?
        {
            return Err(name_in_use());
        }

        let action =
            ActionPerformed::new(actor, "farming.property.update", "property", property.id())
                .before(property_state(&before))
                .after(property_state(&property));
        self.property_repository.save(&property, &action).await?;

        Ok(UpdatePropertyResponse { data: property })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> UpdatePropertyUseCase {
        UpdatePropertyUseCase::new(world.store.clone())
    }

    fn rename(id: Uuid, name: &str) -> UpdatePropertyRequest {
        UpdatePropertyRequest {
            id,
            name: Some(name.to_string()),
        }
    }

    #[tokio::test]
    async fn renames_and_audits_before_and_after() {
        let world = World::new();
        let property = world.property("Paraúna");

        let updated = usecase(&world)
            .handle(
                &world.member(&["field:update"]),
                rename(property.id(), "Paraúna II"),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Paraúna II");
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "farming.property.update");
        assert_eq!(action.before.as_ref().unwrap()["name"], "Paraúna");
        assert_eq!(action.after.as_ref().unwrap()["name"], "Paraúna II");
    }

    #[tokio::test]
    async fn nothing_changed_writes_nothing_and_a_name_in_use_is_a_conflict() {
        let world = World::new();
        let property = world.property("Paraúna");
        world.property("Zebu");

        usecase(&world)
            .handle(&world.owner(), rename(property.id(), " Paraúna "))
            .await
            .unwrap();
        assert!(world.store.actions().is_empty());
        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), rename(property.id(), "Zebu"))
                .await,
            Err(UseCaseError::Conflict {
                code: "property_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_removed_property_is_not_found_and_needs_field_update() {
        let world = World::new();
        let removed = world.removed_property("Antiga");
        let property = world.property("Paraúna");

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), rename(removed.id(), "Nova"))
                .await,
            Err(UseCaseError::NotFound("property"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(&["field:create"]),
                    rename(property.id(), "Nova")
                )
                .await,
            Err(UseCaseError::Forbidden("field:update"))
        ));
    }
}
