use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{machine_state, name_in_use};
use crate::application::repositories::traits::machine_repository::MachineRepository;
use crate::enterprise::entities::machine::Machine;
use crate::enterprise::value_objects::machine_kind::MachineKind;

#[derive(Default)]
pub struct UpdateMachineRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub kind: Option<MachineKind>,
    pub identification: Option<Option<String>>,
    pub active: Option<bool>,
}

pub struct UpdateMachineResponse {
    pub data: Machine,
}

pub struct UpdateMachineUseCase {
    machine_repository: Arc<dyn MachineRepository>,
}

impl UpdateMachineUseCase {
    pub fn new(machine_repository: Arc<dyn MachineRepository>) -> Self {
        Self { machine_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateMachineRequest,
    ) -> Result<UpdateMachineResponse, UseCaseError> {
        actor.require("field:update")?;

        let before = self
            .machine_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("machine"))?;
        let mut machine = before.clone();
        if let Some(name) = request.name.as_deref() {
            machine.rename(name)?;
        }
        if let Some(kind) = request.kind {
            machine.change_kind(kind);
        }
        if let Some(identification) = request.identification {
            machine.change_identification(identification.as_deref())?;
        }
        if let Some(active) = request.active {
            machine.set_active(active);
        }
        if machine == before {
            return Ok(UpdateMachineResponse { data: machine });
        }
        if self
            .machine_repository
            .name_taken(actor.company_id(), machine.name(), Some(machine.id()))
            .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(actor, "farming.machine.update", "machine", machine.id())
            .before(machine_state(&before))
            .after(machine_state(&machine));
        self.machine_repository.save(&machine, &action).await?;

        Ok(UpdateMachineResponse { data: machine })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> UpdateMachineUseCase {
        UpdateMachineUseCase::new(world.store.clone())
    }

    #[tokio::test]
    async fn changes_only_what_is_sent_deactivates_and_audits_before_and_after() {
        let world = World::new();
        let machine = world.machine("Trator azul");
        let change = async |request: UpdateMachineRequest| {
            usecase(&world)
                .handle(&world.member(&["field:update"]), request)
                .await
                .unwrap()
                .data
        };

        let typed = change(UpdateMachineRequest {
            id: machine.id(),
            kind: Some(MachineKind::Truck),
            identification: Some(Some("ABC1D23".to_string())),
            ..Default::default()
        })
        .await;
        let inactive = change(UpdateMachineRequest {
            id: machine.id(),
            identification: Some(None),
            active: Some(false),
            ..Default::default()
        })
        .await;

        assert_eq!(typed.name(), "Trator azul");
        assert_eq!(typed.kind(), MachineKind::Truck);
        assert_eq!(typed.identification(), Some("ABC1D23"));
        assert!(typed.is_active());
        assert_eq!(inactive.identification(), None);
        assert!(!inactive.is_active());
        let actions = world.store.actions();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[1].action, "farming.machine.update");
        assert_eq!(actions[1].before.as_ref().unwrap()["active"], true);
        assert_eq!(actions[1].after.as_ref().unwrap()["active"], false);
    }

    #[tokio::test]
    async fn nothing_changed_writes_nothing_and_a_name_in_use_is_a_conflict() {
        let world = World::new();
        let machine = world.machine("Trator azul");
        world.machine("Trator verde");
        let rename = |name: &str| UpdateMachineRequest {
            id: machine.id(),
            name: Some(name.to_string()),
            ..Default::default()
        };

        usecase(&world)
            .handle(&world.owner(), rename(" Trator azul "))
            .await
            .unwrap();
        assert!(world.store.actions().is_empty());
        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), rename("trator VERDE"))
                .await,
            Err(UseCaseError::Conflict {
                code: "machine_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn another_companys_machine_is_not_found_and_needs_field_update() {
        let world = World::new();
        let machine = world.machine("Trator azul");
        let deactivate = || UpdateMachineRequest {
            id: machine.id(),
            active: Some(false),
            ..Default::default()
        };

        assert!(matches!(
            usecase(&world)
                .handle(&world.stranger(), deactivate())
                .await,
            Err(UseCaseError::NotFound("machine"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&world.member(&["field:create"]), deactivate())
                .await,
            Err(UseCaseError::Forbidden("field:update"))
        ));
    }
}
