use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{active, dryer_state, name_in_use};
use crate::application::repositories::traits::DryerRepository;
use crate::enterprise::entities::dryer::Dryer;

pub struct UpdateDryerRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub temperature_names: Option<[String; 3]>,
}

pub struct UpdateDryerResponse {
    pub data: Dryer,
}

pub struct UpdateDryerUseCase {
    dryer_repository: Arc<dyn DryerRepository>,
}

impl UpdateDryerUseCase {
    pub fn new(dryer_repository: Arc<dyn DryerRepository>) -> Self {
        Self { dryer_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateDryerRequest,
    ) -> Result<UpdateDryerResponse, UseCaseError> {
        actor.require("dryer:update")?;

        let before = active(
            self.dryer_repository.as_ref(),
            actor.company_id(),
            request.id,
        )
        .await?;
        let mut dryer = before.clone();
        if let Some(name) = request.name.as_deref() {
            dryer.rename(name)?;
        }
        if let Some(names) = request.temperature_names.as_ref() {
            dryer.rename_temperatures(names)?;
        }
        if dryer == before {
            return Ok(UpdateDryerResponse { data: dryer });
        }
        if dryer.name() != before.name()
            && self
                .dryer_repository
                .name_taken(actor.company_id(), dryer.name(), Some(dryer.id()))
                .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(actor, "drying.dryer.update", "dryer", dryer.id())
            .before(dryer_state(&before))
            .after(dryer_state(&dryer));
        self.dryer_repository.save(&dryer, &action).await?;

        Ok(UpdateDryerResponse { data: dryer })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, conflict, member};

    fn request(id: Uuid) -> UpdateDryerRequest {
        UpdateDryerRequest {
            id,
            name: None,
            temperature_names: None,
        }
    }

    #[tokio::test]
    async fn renames_the_dryer_and_its_temperatures_and_audits_the_change() {
        let world = World::new();
        let id = world.dryer("Secador 1");
        let names = [
            "Entrada".to_string(),
            "Massa".to_string(),
            "Saída".to_string(),
        ];

        let response = UpdateDryerUseCase::new(world.store.clone())
            .handle(
                &member(world.company_id, &["dryer:update"]),
                UpdateDryerRequest {
                    name: Some("Secador A".to_string()),
                    temperature_names: Some(names.clone()),
                    ..request(id)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.temperature_names(), &names);
        assert_eq!(world.store.dryer(id).unwrap().name(), "Secador A");
        let actions = world.store.actions();
        assert_eq!(actions[0].action, "drying.dryer.update");
        assert_eq!(actions[0].before.as_ref().unwrap()["name"], "Secador 1");
        assert_eq!(
            actions[0].after.as_ref().unwrap()["temperature_names"][1],
            "Massa"
        );
    }

    #[tokio::test]
    async fn the_same_values_write_nothing_and_a_name_in_use_is_a_conflict() {
        let world = World::new();
        let id = world.dryer("Secador 1");
        world.dryer("Secador 2");
        let usecase = UpdateDryerUseCase::new(world.store.clone());
        let actor = member(world.company_id, &["dryer:update"]);

        usecase
            .handle(
                &actor,
                UpdateDryerRequest {
                    name: Some(" Secador 1".to_string()),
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
                        UpdateDryerRequest {
                            name: Some("secador 2".to_string()),
                            ..request(id)
                        },
                    )
                    .await
            ),
            "dryer_name_in_use"
        );
        assert!(matches!(
            usecase
                .handle(&member(world.company_id, &["dryer:read"]), request(id))
                .await,
            Err(UseCaseError::Forbidden("dryer:update"))
        ));
    }
}
