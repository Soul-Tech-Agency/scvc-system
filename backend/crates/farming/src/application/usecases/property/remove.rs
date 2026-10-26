use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::property_state;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::property::Property;

pub struct RemovePropertyRequest {
    pub id: Uuid,
}

pub struct RemovePropertyResponse {
    pub data: Property,
}

pub struct RemovePropertyUseCase {
    property_repository: Arc<dyn PropertyRepository>,
}

impl RemovePropertyUseCase {
    pub fn new(property_repository: Arc<dyn PropertyRepository>) -> Self {
        Self {
            property_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePropertyRequest,
    ) -> Result<RemovePropertyResponse, UseCaseError> {
        actor.require("field:delete")?;

        let before = self
            .property_repository
            .find(actor.company_id(), request.id)
            .await?
            .filter(|property| !property.is_removed())
            .ok_or(UseCaseError::NotFound("property"))?;
        let mut property = before.clone();
        property.remove(Utc::now());

        let action =
            ActionPerformed::new(actor, "farming.property.remove", "property", property.id())
                .before(property_state(&before))
                .after(property_state(&property));
        self.property_repository.save(&property, &action).await?;

        Ok(RemovePropertyResponse { data: property })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn removes_the_property_and_its_fields_keep_it() {
        let world = World::new();
        let property = world.property("Paraúna");
        let field = world.field(Some(&property), "Talhão A", 10_000);
        let usecase = RemovePropertyUseCase::new(world.store.clone());

        let removed = usecase
            .handle(
                &world.member(&["field:delete"]),
                RemovePropertyRequest { id: property.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert_eq!(
            world.store.field(field.id()).unwrap().property_id(),
            Some(property.id())
        );
        assert_eq!(world.store.actions()[0].action, "farming.property.remove");
        assert!(matches!(
            usecase
                .handle(&world.owner(), RemovePropertyRequest { id: property.id() })
                .await,
            Err(UseCaseError::NotFound("property"))
        ));
    }

    #[tokio::test]
    async fn needs_field_delete() {
        let world = World::new();
        let property = world.property("Paraúna");

        assert!(matches!(
            RemovePropertyUseCase::new(world.store.clone())
                .handle(
                    &world.member(&["field:update"]),
                    RemovePropertyRequest { id: property.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("field:delete"))
        ));
    }

    #[tokio::test]
    async fn another_companys_property_is_not_found() {
        let world = World::new();
        let parauna = world.property("Paraúna");

        let result = RemovePropertyUseCase::new(world.store.clone())
            .handle(
                &world.stranger(),
                RemovePropertyRequest { id: parauna.id() },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("property"))));
        assert!(world.store.actions().is_empty());
    }
}
