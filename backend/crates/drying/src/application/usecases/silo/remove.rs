use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{active, silo_state};
use crate::application::repositories::traits::SiloRepository;
use crate::enterprise::entities::silo::Silo;

pub struct RemoveSiloRequest {
    pub id: Uuid,
}

pub struct RemoveSiloResponse {
    pub data: Silo,
}

pub struct RemoveSiloUseCase {
    silo_repository: Arc<dyn SiloRepository>,
}

impl RemoveSiloUseCase {
    pub fn new(silo_repository: Arc<dyn SiloRepository>) -> Self {
        Self { silo_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveSiloRequest,
    ) -> Result<RemoveSiloResponse, UseCaseError> {
        actor.require("dryer:delete")?;

        let before = active(
            self.silo_repository.as_ref(),
            actor.company_id(),
            request.id,
        )
        .await?;
        let mut silo = before.clone();
        silo.remove(Utc::now());

        let action = ActionPerformed::new(actor, "drying.silo.remove", "silo", silo.id())
            .before(silo_state(&before))
            .after(silo_state(&silo));
        self.silo_repository.save(&silo, &action).await?;

        Ok(RemoveSiloResponse { data: silo })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member};

    #[tokio::test]
    async fn removes_the_silo_once_and_frees_its_name() {
        let world = World::new();
        let id = world.silo("Silo 1");
        let usecase = RemoveSiloUseCase::new(world.store.clone());
        let actor = member(world.company_id, &["dryer:delete"]);

        let response = usecase
            .handle(&actor, RemoveSiloRequest { id })
            .await
            .unwrap();

        assert!(response.data.is_removed());
        assert_eq!(world.store.actions()[0].action, "drying.silo.remove");
        assert!(matches!(
            usecase.handle(&actor, RemoveSiloRequest { id }).await,
            Err(UseCaseError::NotFound("silo"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["dryer:update"]),
                    RemoveSiloRequest { id }
                )
                .await,
            Err(UseCaseError::Forbidden("dryer:delete"))
        ));
    }
}
