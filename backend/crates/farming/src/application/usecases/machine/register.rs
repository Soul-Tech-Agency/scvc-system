use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{machine_state, name_in_use};
use crate::application::repositories::traits::machine_repository::MachineRepository;
use crate::enterprise::entities::machine::Machine;
use crate::enterprise::value_objects::machine_kind::MachineKind;

pub struct RegisterMachineRequest {
    pub name: String,
    pub kind: MachineKind,
    pub identification: Option<String>,
}

pub struct RegisterMachineResponse {
    pub data: Machine,
}

pub struct RegisterMachineUseCase {
    machine_repository: Arc<dyn MachineRepository>,
}

impl RegisterMachineUseCase {
    pub fn new(machine_repository: Arc<dyn MachineRepository>) -> Self {
        Self { machine_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterMachineRequest,
    ) -> Result<RegisterMachineResponse, UseCaseError> {
        actor.require("field:create")?;

        let machine = Machine::new(
            actor.company_id(),
            &request.name,
            request.kind,
            request.identification.as_deref(),
        )?;
        if self
            .machine_repository
            .name_taken(actor.company_id(), machine.name(), None)
            .await?
        {
            return Err(name_in_use());
        }

        let action =
            ActionPerformed::new(actor, "farming.machine.register", "machine", machine.id())
                .after(machine_state(&machine));
        self.machine_repository.register(&machine, &action).await?;

        Ok(RegisterMachineResponse { data: machine })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> RegisterMachineUseCase {
        RegisterMachineUseCase::new(world.store.clone())
    }

    fn request(name: &str) -> RegisterMachineRequest {
        RegisterMachineRequest {
            name: name.to_string(),
            kind: MachineKind::Harvester,
            identification: Some("SN-1".to_string()),
        }
    }

    #[tokio::test]
    async fn registers_an_active_machine_and_audits_it() {
        let world = World::new();

        let machine = usecase(&world)
            .handle(&world.owner(), request(" Colheitadeira "))
            .await
            .unwrap()
            .data;

        assert_eq!(machine.name(), "Colheitadeira");
        assert_eq!(world.store.machine(machine.id()), Some(machine));
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "farming.machine.register");
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["kind"], "harvester");
        assert_eq!(after["identification"], "SN-1");
        assert_eq!(after["active"], true);
    }

    #[tokio::test]
    async fn a_name_in_use_in_any_case_is_a_conflict_but_another_companys_is_not() {
        let world = World::new();
        world.machine("Trator azul");

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), request("TRATOR AZUL"))
                .await,
            Err(UseCaseError::Conflict {
                code: "machine_name_in_use",
                ..
            })
        ));
        assert!(
            usecase(&world)
                .handle(&world.stranger(), request("Trator azul"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn needs_field_create() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(&world.member(&["field:read"]), request("Trator azul"))
                .await,
            Err(UseCaseError::Forbidden("field:create"))
        ));
    }
}
