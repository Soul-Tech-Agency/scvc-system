use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{active, name_in_use, silo_state};
use crate::application::repositories::traits::SiloRepository;
use crate::enterprise::entities::silo::Silo;

pub struct UpdateSiloRequest {
    pub id: Uuid,
    pub name: Option<String>,
}

pub struct UpdateSiloResponse {
    pub data: Silo,
}

pub struct UpdateSiloUseCase {
    silo_repository: Arc<dyn SiloRepository>,
}

impl UpdateSiloUseCase {
    pub fn new(silo_repository: Arc<dyn SiloRepository>) -> Self {
        Self { silo_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSiloRequest,
    ) -> Result<UpdateSiloResponse, UseCaseError> {
        actor.require("dryer:update")?;

        let before = active(
            self.silo_repository.as_ref(),
            actor.company_id(),
            request.id,
        )
        .await?;
        let mut silo = before.clone();
        if let Some(name) = request.name.as_deref() {
            silo.rename(name)?;
        }
        if silo == before {
            return Ok(UpdateSiloResponse { data: silo });
        }
        if silo.name() != before.name()
            && self
                .silo_repository
                .name_taken(actor.company_id(), silo.name(), Some(silo.id()))
                .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(actor, "drying.silo.update", "silo", silo.id())
            .before(silo_state(&before))
            .after(silo_state(&silo));
        self.silo_repository.save(&silo, &action).await?;

        Ok(UpdateSiloResponse { data: silo })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, conflict, member};

    fn request(id: Uuid) -> UpdateSiloRequest {
        UpdateSiloRequest { id, name: None }
    }

    #[tokio::test]
    async fn renames_the_silo_and_audits_the_change() {
        let world = World::new();
        let id = world.silo("Silo 1");

        let response = UpdateSiloUseCase::new(world.store.clone())
            .handle(
                &member(world.company_id, &["dryer:update"]),
                UpdateSiloRequest {
                    name: Some("Silo A".to_string()),
                    ..request(id)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.name(), "Silo A");
        assert_eq!(world.store.silo(id).unwrap().name(), "Silo A");
        let actions = world.store.actions();
        assert_eq!(actions[0].action, "drying.silo.update");
        assert_eq!(actions[0].before.as_ref().unwrap()["name"], "Silo 1");
        assert_eq!(actions[0].after.as_ref().unwrap()["name"], "Silo A");
    }

    #[tokio::test]
    async fn the_same_values_write_nothing_and_a_name_in_use_is_a_conflict() {
        let world = World::new();
        let id = world.silo("Silo 1");
        world.silo("Silo 2");
        let usecase = UpdateSiloUseCase::new(world.store.clone());
        let actor = member(world.company_id, &["dryer:update"]);

        usecase
            .handle(
                &actor,
                UpdateSiloRequest {
                    name: Some(" Silo 1".to_string()),
                    ..request(id)
                },
            )
            .await
            .unwrap();
        assert!(world.store.actions().is_empty());
        assert_eq!(
            conflict(
                usecase
                    .handle(
                        &actor,
                        UpdateSiloRequest {
                            name: Some("silo 2".to_string()),
                            ..request(id)
                        },
                    )
                    .await
            ),
            "silo_name_in_use"
        );
        assert!(matches!(
            usecase
                .handle(&member(world.company_id, &["dryer:read"]), request(id))
                .await,
            Err(UseCaseError::Forbidden("dryer:update"))
        ));
    }
}
