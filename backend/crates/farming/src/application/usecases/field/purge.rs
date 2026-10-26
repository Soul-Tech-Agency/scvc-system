use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::field_state;
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{FieldDetails, field_details};

pub struct PurgeFieldRequest {
    pub id: Uuid,
}

pub struct PurgeFieldResponse {
    pub data: FieldDetails,
}

pub struct PurgeFieldUseCase {
    property_repository: Arc<dyn PropertyRepository>,
    field_repository: Arc<dyn FieldRepository>,
}

impl PurgeFieldUseCase {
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
        request: PurgeFieldRequest,
    ) -> Result<PurgeFieldResponse, UseCaseError> {
        actor.require_owner()?;

        let field = self
            .field_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("field"))?;
        if self
            .field_repository
            .in_use(actor.company_id(), field.id())
            .await?
        {
            return Err(DomainError::Rule {
                code: "field_in_use",
                message: "O talhão já tem plantios e não pode ser apagado.".to_string(),
            }
            .into());
        }

        let mut details = field_details(
            self.property_repository.as_ref(),
            actor.company_id(),
            vec![field.clone()],
        )
        .await?;
        let action = ActionPerformed::new(actor, "farming.field.purge", "field", field.id())
            .before(field_state(&field));
        self.field_repository.purge(&field, &action).await?;

        Ok(PurgeFieldResponse {
            data: details.remove(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> PurgeFieldUseCase {
        PurgeFieldUseCase::new(world.store.clone(), world.store.clone())
    }

    #[tokio::test]
    async fn the_owner_purges_a_field_without_plantings() {
        let world = World::new();
        let field = world.removed_field(None, "Talhão A");

        usecase(&world)
            .handle(&world.owner(), PurgeFieldRequest { id: field.id() })
            .await
            .unwrap();

        assert!(world.store.field(field.id()).is_none());
        assert_eq!(world.store.actions()[0].action, "farming.field.purge");
    }

    #[tokio::test]
    async fn a_field_with_plantings_is_in_use_and_only_the_owner_purges() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        world.planting(&field, &world.soybean());

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), PurgeFieldRequest { id: field.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "field_in_use",
                ..
            }))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(&["field:delete"]),
                    PurgeFieldRequest { id: field.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }
}
