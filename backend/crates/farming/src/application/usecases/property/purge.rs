use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::property_state;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::property::Property;

pub struct PurgePropertyRequest {
    pub id: Uuid,
}

pub struct PurgePropertyResponse {
    pub data: Property,
}

pub struct PurgePropertyUseCase {
    property_repository: Arc<dyn PropertyRepository>,
}

impl PurgePropertyUseCase {
    pub fn new(property_repository: Arc<dyn PropertyRepository>) -> Self {
        Self {
            property_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgePropertyRequest,
    ) -> Result<PurgePropertyResponse, UseCaseError> {
        actor.require_owner()?;

        let property = self
            .property_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("property"))?;
        if self
            .property_repository
            .in_use(actor.company_id(), property.id())
            .await?
        {
            return Err(DomainError::Rule {
                code: "property_in_use",
                message: "A propriedade já tem talhões e não pode ser apagada.".to_string(),
            }
            .into());
        }

        let action =
            ActionPerformed::new(actor, "farming.property.purge", "property", property.id())
                .before(property_state(&property));
        self.property_repository.purge(&property, &action).await?;

        Ok(PurgePropertyResponse { data: property })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> PurgePropertyUseCase {
        PurgePropertyUseCase::new(world.store.clone())
    }

    #[tokio::test]
    async fn the_owner_purges_a_property_no_field_ever_used_removed_or_not() {
        let world = World::new();
        let removed = world.removed_property("Antiga");

        let purged = usecase(&world)
            .handle(&world.owner(), PurgePropertyRequest { id: removed.id() })
            .await
            .unwrap()
            .data;

        assert_eq!(purged, removed);
        assert!(world.store.property(removed.id()).is_none());
        assert_eq!(world.store.actions()[0].action, "farming.property.purge");
    }

    #[tokio::test]
    async fn a_property_a_field_uses_or_used_is_in_use() {
        let world = World::new();
        let property = world.property("Paraúna");
        let mut field = world.field(Some(&property), "Talhão A", 10_000);
        field.remove(chrono::Utc::now());

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), PurgePropertyRequest { id: property.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "property_in_use",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_the_owner_purges() {
        let world = World::new();
        let property = world.property("Paraúna");

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(&["field:delete"]),
                    PurgePropertyRequest { id: property.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }
}
