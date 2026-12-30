use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, UseCaseError};

use crate::application::repositories::traits::machine_repository::{
    MachineFilter, MachineRepository,
};
use crate::application::usecases::{page_request, search};
use crate::enterprise::entities::machine::Machine;

pub struct ListMachinesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub search: Option<String>,
    pub active: Option<bool>,
}

pub struct ListMachinesResponse {
    pub data: Vec<Machine>,
    pub meta: PageMeta,
}

pub struct ListMachinesUseCase {
    machine_repository: Arc<dyn MachineRepository>,
}

impl ListMachinesUseCase {
    pub fn new(machine_repository: Arc<dyn MachineRepository>) -> Self {
        Self { machine_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMachinesRequest,
    ) -> Result<ListMachinesResponse, UseCaseError> {
        actor.require("field:read")?;
        let page = page_request(request.page, request.per_page)?;
        let filter = MachineFilter {
            search: search(request.search.as_deref())?,
            active: request.active,
        };

        let machines = self
            .machine_repository
            .list(actor.company_id(), &filter, &page)
            .await?;

        Ok(ListMachinesResponse {
            data: machines.items,
            meta: PageMeta::new(&page, machines.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::value_objects::machine_kind::MachineKind;

    #[tokio::test]
    async fn lists_the_companys_machines_by_name_and_filters_by_text_and_active() {
        let world = World::new();
        let tractor = world.machine("Trator azul");
        let mut sold = Machine::new(
            world.company_id,
            "Caminhão",
            MachineKind::Truck,
            Some("ABC1D23"),
        )
        .unwrap();
        sold.set_active(false);
        world.store.add_machine(sold.clone());
        World::new().machine("Outra");
        let usecase = ListMachinesUseCase::new(world.store.clone());
        let listed = async |search: Option<&str>, active: Option<bool>| {
            usecase
                .handle(
                    &world.member(&["field:read"]),
                    ListMachinesRequest {
                        page: None,
                        per_page: None,
                        search: search.map(str::to_string),
                        active,
                    },
                )
                .await
                .unwrap()
                .data
        };

        assert_eq!(listed(None, None).await, [sold.clone(), tractor.clone()]);
        assert_eq!(listed(None, Some(true)).await, [tractor]);
        assert_eq!(listed(Some("abc"), None).await, [sold]);
    }

    #[tokio::test]
    async fn needs_field_read() {
        let world = World::new();
        let request = ListMachinesRequest {
            page: None,
            per_page: None,
            search: None,
            active: None,
        };

        assert!(matches!(
            ListMachinesUseCase::new(world.store.clone())
                .handle(&world.member(&["field:create"]), request)
                .await,
            Err(UseCaseError::Forbidden("field:read"))
        ));
    }
}
