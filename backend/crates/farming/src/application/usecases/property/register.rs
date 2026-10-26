use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{name_in_use, property_state};
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::property::Property;

pub struct RegisterPropertyRequest {
    pub name: String,
}

pub struct RegisterPropertyResponse {
    pub data: Property,
}

pub struct RegisterPropertyUseCase {
    property_repository: Arc<dyn PropertyRepository>,
}

impl RegisterPropertyUseCase {
    pub fn new(property_repository: Arc<dyn PropertyRepository>) -> Self {
        Self {
            property_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPropertyRequest,
    ) -> Result<RegisterPropertyResponse, UseCaseError> {
        actor.require("field:create")?;

        let property = Property::new(actor.company_id(), &request.name)?;
        if self
            .property_repository
            .name_taken(actor.company_id(), property.name(), None)
            .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(
            actor,
            "farming.property.register",
            "property",
            property.id(),
        )
        .after(property_state(&property));
        self.property_repository
            .register(&property, &action)
            .await?;

        Ok(RegisterPropertyResponse { data: property })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> RegisterPropertyUseCase {
        RegisterPropertyUseCase::new(world.store.clone())
    }

    fn request(name: &str) -> RegisterPropertyRequest {
        RegisterPropertyRequest {
            name: name.to_string(),
        }
    }

    #[tokio::test]
    async fn registers_a_property_and_audits_it() {
        let world = World::new();

        let property = usecase(&world)
            .handle(&world.owner(), request(" Paraúna "))
            .await
            .unwrap()
            .data;

        assert_eq!(property.name(), "Paraúna");
        assert_eq!(world.store.property(property.id()), Some(property));
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "farming.property.register");
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_name_in_use_is_a_conflict_but_a_removed_one_or_another_companys_is_not() {
        let world = World::new();
        world.property("Paraúna");
        world.removed_property("Antiga");

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), request("Paraúna"))
                .await,
            Err(UseCaseError::Conflict {
                code: "property_name_in_use",
                ..
            })
        ));
        assert!(
            usecase(&world)
                .handle(&world.stranger(), request("Paraúna"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn needs_field_create() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(&world.member(&["field:read"]), request("Paraúna"))
                .await,
            Err(UseCaseError::Forbidden("field:create"))
        ));
    }
}
