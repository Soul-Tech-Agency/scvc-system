use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{dryer_state, name_in_use};
use crate::application::repositories::traits::DryerRepository;
use crate::enterprise::entities::dryer::Dryer;

pub struct RegisterDryerRequest {
    pub name: String,
    pub temperature_names: Option<[String; 3]>,
}

pub struct RegisterDryerResponse {
    pub data: Dryer,
}

pub struct RegisterDryerUseCase {
    dryer_repository: Arc<dyn DryerRepository>,
}

impl RegisterDryerUseCase {
    pub fn new(dryer_repository: Arc<dyn DryerRepository>) -> Self {
        Self { dryer_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterDryerRequest,
    ) -> Result<RegisterDryerResponse, UseCaseError> {
        actor.require("dryer:create")?;

        let dryer = Dryer::new(
            actor.company_id(),
            &request.name,
            request.temperature_names.as_ref(),
        )?;
        if self
            .dryer_repository
            .name_taken(actor.company_id(), dryer.name(), None)
            .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(actor, "drying.dryer.register", "dryer", dryer.id())
            .after(dryer_state(&dryer));
        self.dryer_repository.register(&dryer, &action).await?;

        Ok(RegisterDryerResponse { data: dryer })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, conflict, member, owner};

    fn request(name: &str) -> RegisterDryerRequest {
        RegisterDryerRequest {
            name: name.to_string(),
            temperature_names: None,
        }
    }

    #[tokio::test]
    async fn registers_a_dryer_with_the_default_temperature_names_and_audits_it() {
        let world = World::new();

        let response = RegisterDryerUseCase::new(world.store.clone())
            .handle(
                &member(world.company_id, &["dryer:create"]),
                request(" Secador 1 "),
            )
            .await
            .unwrap();

        assert_eq!(response.data.name(), "Secador 1");
        assert_eq!(response.data.temperature_names()[2], "Temperatura 3");
        assert_eq!(world.store.dryer(response.data.id()), Some(response.data));
        let actions = world.store.actions();
        assert_eq!(actions[0].action, "drying.dryer.register");
        assert_eq!(actions[0].after.as_ref().unwrap()["name"], "Secador 1");
        assert!(actions[0].personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_name_in_use_in_any_case_is_a_conflict_and_other_companies_do_not_count() {
        let world = World::new();
        world.dryer("Secador 1");
        let usecase = RegisterDryerUseCase::new(world.store.clone());

        assert_eq!(
            conflict(
                usecase
                    .handle(&owner(world.company_id), request("SECADOR 1"))
                    .await
            ),
            "dryer_name_in_use"
        );
        assert!(
            usecase
                .handle(&owner(Uuid::now_v7()), request("Secador 1"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn requires_dryer_create() {
        let world = World::new();

        assert!(matches!(
            RegisterDryerUseCase::new(world.store.clone())
                .handle(
                    &member(world.company_id, &["dryer:read"]),
                    request("Secador 1")
                )
                .await,
            Err(UseCaseError::Forbidden("dryer:create"))
        ));
    }
}
