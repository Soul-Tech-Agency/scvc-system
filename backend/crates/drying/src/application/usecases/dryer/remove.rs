use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{active, dryer_state};
use crate::application::repositories::traits::DryerRepository;
use crate::enterprise::entities::dryer::Dryer;

pub struct RemoveDryerRequest {
    pub id: Uuid,
}

pub struct RemoveDryerResponse {
    pub data: Dryer,
}

pub struct RemoveDryerUseCase {
    dryer_repository: Arc<dyn DryerRepository>,
}

impl RemoveDryerUseCase {
    pub fn new(dryer_repository: Arc<dyn DryerRepository>) -> Self {
        Self { dryer_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveDryerRequest,
    ) -> Result<RemoveDryerResponse, UseCaseError> {
        actor.require("dryer:delete")?;

        let before = active(
            self.dryer_repository.as_ref(),
            actor.company_id(),
            request.id,
        )
        .await?;
        let mut dryer = before.clone();
        dryer.remove(Utc::now());

        let action = ActionPerformed::new(actor, "drying.dryer.remove", "dryer", dryer.id())
            .before(dryer_state(&before))
            .after(dryer_state(&dryer));
        self.dryer_repository.save(&dryer, &action).await?;

        Ok(RemoveDryerResponse { data: dryer })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member};

    #[tokio::test]
    async fn removes_the_dryer_once_and_frees_its_name() {
        let world = World::new();
        let id = world.dryer("Secador 1");
        let usecase = RemoveDryerUseCase::new(world.store.clone());
        let actor = member(world.company_id, &["dryer:delete"]);

        let response = usecase
            .handle(&actor, RemoveDryerRequest { id })
            .await
            .unwrap();

        assert!(response.data.is_removed());
        assert_eq!(world.store.actions()[0].action, "drying.dryer.remove");
        assert!(matches!(
            usecase.handle(&actor, RemoveDryerRequest { id }).await,
            Err(UseCaseError::NotFound("dryer"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["dryer:update"]),
                    RemoveDryerRequest { id }
                )
                .await,
            Err(UseCaseError::Forbidden("dryer:delete"))
        ));
    }
}
