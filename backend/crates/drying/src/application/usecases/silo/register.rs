use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{name_in_use, silo_state};
use crate::application::repositories::traits::SiloRepository;
use crate::enterprise::entities::silo::Silo;

pub struct RegisterSiloRequest {
    pub name: String,
}

pub struct RegisterSiloResponse {
    pub data: Silo,
}

pub struct RegisterSiloUseCase {
    silo_repository: Arc<dyn SiloRepository>,
}

impl RegisterSiloUseCase {
    pub fn new(silo_repository: Arc<dyn SiloRepository>) -> Self {
        Self { silo_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterSiloRequest,
    ) -> Result<RegisterSiloResponse, UseCaseError> {
        actor.require("dryer:create")?;

        let silo = Silo::new(actor.company_id(), &request.name)?;
        if self
            .silo_repository
            .name_taken(actor.company_id(), silo.name(), None)
            .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(actor, "drying.silo.register", "silo", silo.id())
            .after(silo_state(&silo));
        self.silo_repository.register(&silo, &action).await?;

        Ok(RegisterSiloResponse { data: silo })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, conflict, member, owner};

    fn request(name: &str) -> RegisterSiloRequest {
        RegisterSiloRequest {
            name: name.to_string(),
        }
    }

    #[tokio::test]
    async fn registers_a_silo_and_audits_it() {
        let world = World::new();

        let response = RegisterSiloUseCase::new(world.store.clone())
            .handle(
                &member(world.company_id, &["dryer:create"]),
                request(" Silo 1 "),
            )
            .await
            .unwrap();

        assert_eq!(response.data.name(), "Silo 1");
        assert_eq!(world.store.silo(response.data.id()), Some(response.data));
        let actions = world.store.actions();
        assert_eq!(actions[0].action, "drying.silo.register");
        assert_eq!(actions[0].after.as_ref().unwrap()["name"], "Silo 1");
        assert!(actions[0].personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_name_in_use_in_any_case_is_a_conflict_and_other_companies_do_not_count() {
        let world = World::new();
        world.silo("Silo 1");
        let usecase = RegisterSiloUseCase::new(world.store.clone());

        assert_eq!(
            conflict(
                usecase
                    .handle(&owner(world.company_id), request("SILO 1"))
                    .await
            ),
            "silo_name_in_use"
        );
        assert!(
            usecase
                .handle(&owner(Uuid::now_v7()), request("Silo 1"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn requires_silo_create() {
        let world = World::new();

        assert!(matches!(
            RegisterSiloUseCase::new(world.store.clone())
                .handle(
                    &member(world.company_id, &["dryer:read"]),
                    request("Silo 1")
                )
                .await,
            Err(UseCaseError::Forbidden("dryer:create"))
        ));
    }
}
