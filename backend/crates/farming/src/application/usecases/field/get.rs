use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::field_repository::FieldRepository;
use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::application::usecases::{FieldDetails, field_details};

pub struct GetFieldRequest {
    pub id: Uuid,
}

pub struct GetFieldResponse {
    pub data: FieldDetails,
}

pub struct GetFieldUseCase {
    property_repository: Arc<dyn PropertyRepository>,
    field_repository: Arc<dyn FieldRepository>,
}

impl GetFieldUseCase {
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
        request: GetFieldRequest,
    ) -> Result<GetFieldResponse, UseCaseError> {
        actor.require("field:read")?;

        let field = self
            .field_repository
            .find(actor.company_id(), request.id)
            .await?
            .filter(|field| !field.is_removed())
            .ok_or(UseCaseError::NotFound("field"))?;

        let mut details = field_details(
            self.property_repository.as_ref(),
            actor.company_id(),
            vec![field],
        )
        .await?;
        Ok(GetFieldResponse {
            data: details.remove(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn gets_the_field_with_its_removed_propertys_name_but_not_a_removed_field() {
        let world = World::new();
        let removed_property = world.removed_property("Antiga");
        let field = world.field(Some(&removed_property), "Talhão A", 10_000);
        let gone = world.removed_field(None, "Talhão Z");
        let usecase = GetFieldUseCase::new(world.store.clone(), world.store.clone());

        let found = usecase
            .handle(
                &world.member(&["field:read"]),
                GetFieldRequest { id: field.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(found.property_name.as_deref(), Some("Antiga"));
        assert!(matches!(
            usecase
                .handle(&world.owner(), GetFieldRequest { id: gone.id() })
                .await,
            Err(UseCaseError::NotFound("field"))
        ));
        assert!(matches!(
            usecase
                .handle(&world.stranger(), GetFieldRequest { id: field.id() })
                .await,
            Err(UseCaseError::NotFound("field"))
        ));
    }
}
