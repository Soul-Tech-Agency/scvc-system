use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::property_repository::PropertyRepository;
use crate::enterprise::entities::property::Property;

pub struct GetPropertyRequest {
    pub id: Uuid,
}

pub struct GetPropertyResponse {
    pub data: Property,
}

pub struct GetPropertyUseCase {
    property_repository: Arc<dyn PropertyRepository>,
}

impl GetPropertyUseCase {
    pub fn new(property_repository: Arc<dyn PropertyRepository>) -> Self {
        Self {
            property_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPropertyRequest,
    ) -> Result<GetPropertyResponse, UseCaseError> {
        actor.require("field:read")?;

        let property = self
            .property_repository
            .find(actor.company_id(), request.id)
            .await?
            .filter(|property| !property.is_removed())
            .ok_or(UseCaseError::NotFound("property"))?;

        Ok(GetPropertyResponse { data: property })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn gets_a_property_of_the_company_only() {
        let world = World::new();
        let property = world.property("Paraúna");
        let usecase = GetPropertyUseCase::new(world.store.clone());

        let found = usecase
            .handle(
                &world.member(&["field:read"]),
                GetPropertyRequest { id: property.id() },
            )
            .await
            .unwrap();

        assert_eq!(found.data, property);
        assert!(matches!(
            usecase
                .handle(&world.stranger(), GetPropertyRequest { id: property.id() })
                .await,
            Err(UseCaseError::NotFound("property"))
        ));
        assert!(matches!(
            usecase
                .handle(&world.member(&[]), GetPropertyRequest { id: property.id() })
                .await,
            Err(UseCaseError::Forbidden("field:read"))
        ));
    }
}
