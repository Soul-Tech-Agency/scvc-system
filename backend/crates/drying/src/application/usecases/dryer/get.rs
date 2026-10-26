use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::active;
use crate::application::repositories::traits::DryerRepository;
use crate::enterprise::entities::dryer::Dryer;

pub struct GetDryerRequest {
    pub id: Uuid,
}

pub struct GetDryerResponse {
    pub data: Dryer,
}

pub struct GetDryerUseCase {
    dryer_repository: Arc<dyn DryerRepository>,
}

impl GetDryerUseCase {
    pub fn new(dryer_repository: Arc<dyn DryerRepository>) -> Self {
        Self { dryer_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetDryerRequest,
    ) -> Result<GetDryerResponse, UseCaseError> {
        actor.require("dryer:read")?;

        Ok(GetDryerResponse {
            data: active(
                self.dryer_repository.as_ref(),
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
    async fn gets_a_dryer_of_the_company_only() {
        let world = World::new();
        let id = world.dryer("Secador 1");
        let usecase = GetDryerUseCase::new(world.store.clone());

        let response = usecase
            .handle(
                &member(world.company_id, &["dryer:read"]),
                GetDryerRequest { id },
            )
            .await
            .unwrap();
        assert_eq!(response.data.name(), "Secador 1");
        assert!(matches!(
            usecase
                .handle(&owner(Uuid::now_v7()), GetDryerRequest { id })
                .await,
            Err(UseCaseError::NotFound("dryer"))
        ));
        assert!(matches!(
            usecase
                .handle(&member(world.company_id, &[]), GetDryerRequest { id })
                .await,
            Err(UseCaseError::Forbidden("dryer:read"))
        ));
    }
}
