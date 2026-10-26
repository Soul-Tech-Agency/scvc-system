use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::field_state;
use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{FieldDetails, field_details};

pub struct RemoveFieldRequest {
    pub id: Uuid,
}

pub struct RemoveFieldResponse {
    pub data: FieldDetails,
}

pub struct RemoveFieldUseCase {
    property_repository: Arc<dyn PropertyRepository>,
    field_repository: Arc<dyn FieldRepository>,
}

impl RemoveFieldUseCase {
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
        request: RemoveFieldRequest,
    ) -> Result<RemoveFieldResponse, UseCaseError> {
        actor.require("field:delete")?;

        let before = self
            .field_repository
            .find(actor.company_id(), request.id)
            .await?
            .filter(|field| !field.is_removed())
            .ok_or(UseCaseError::NotFound("field"))?;
        let mut field = before.clone();
        field.remove(Utc::now());

        let action = ActionPerformed::new(actor, "farming.field.remove", "field", field.id())
            .before(field_state(&before))
            .after(field_state(&field));
        self.field_repository.save(&field, &action).await?;

        let mut details = field_details(
            self.property_repository.as_ref(),
            actor.company_id(),
            vec![field],
        )
        .await?;
        Ok(RemoveFieldResponse {
            data: details.remove(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn removes_a_field_with_plantings_which_stay_as_history() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let usecase = RemoveFieldUseCase::new(world.store.clone(), world.store.clone());

        let removed = usecase
            .handle(
                &world.member(&["field:delete"]),
                RemoveFieldRequest { id: field.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.field.is_removed());
        assert!(world.store.planting(planting.id()).is_some());
        assert_eq!(world.store.actions()[0].action, "farming.field.remove");
        assert!(matches!(
            usecase
                .handle(&world.owner(), RemoveFieldRequest { id: field.id() })
                .await,
            Err(UseCaseError::NotFound("field"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &world.member(&["field:update"]),
                    RemoveFieldRequest { id: field.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("field:delete"))
        ));
    }

    #[tokio::test]
    async fn another_companys_field_is_not_found() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);

        let result = RemoveFieldUseCase::new(world.store.clone(), world.store.clone())
            .handle(&world.stranger(), RemoveFieldRequest { id: field.id() })
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("field"))));
        assert!(world.store.actions().is_empty());
    }
}
