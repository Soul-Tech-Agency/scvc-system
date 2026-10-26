use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::active;
use crate::application::repositories::traits::SiloRepository;
use crate::enterprise::entities::silo::Silo;

pub struct GetSiloRequest {
    pub id: Uuid,
}

pub struct GetSiloResponse {
    pub data: Silo,
}

pub struct GetSiloUseCase {
    silo_repository: Arc<dyn SiloRepository>,
}

impl GetSiloUseCase {
    pub fn new(silo_repository: Arc<dyn SiloRepository>) -> Self {
        Self { silo_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetSiloRequest,
    ) -> Result<GetSiloResponse, UseCaseError> {
        actor.require("dryer:read")?;

        Ok(GetSiloResponse {
            data: active(
                self.silo_repository.as_ref(),
                actor.company_id(),
                request.id,
            )
            .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};

    #[tokio::test]
    async fn gets_a_silo_of_the_company_only() {
        let world = World::new();
        let id = world.silo("Silo 1");
        let usecase = GetSiloUseCase::new(world.store.clone());

        let response = usecase
            .handle(
                &member(world.company_id, &["dryer:read"]),
                GetSiloRequest { id },
            )
            .await
            .unwrap();
        assert_eq!(response.data.name(), "Silo 1");
        assert!(matches!(
            usecase
                .handle(&owner(Uuid::now_v7()), GetSiloRequest { id })
                .await,
            Err(UseCaseError::NotFound("silo"))
        ));
        assert!(matches!(
            usecase
                .handle(&member(world.company_id, &[]), GetSiloRequest { id })
                .await,
            Err(UseCaseError::Forbidden("dryer:read"))
        ));
    }
}
