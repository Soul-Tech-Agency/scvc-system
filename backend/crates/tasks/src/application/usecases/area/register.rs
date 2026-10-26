use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{area_state, name_in_use};
use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::enterprise::entities::area::Area;

pub struct RegisterAreaRequest {
    pub name: String,
}

pub struct RegisterAreaResponse {
    pub data: Area,
}

pub struct RegisterAreaUseCase {
    area_repository: Arc<dyn AreaRepository>,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl RegisterAreaUseCase {
    pub fn new(
        area_repository: Arc<dyn AreaRepository>,
        unit_of_work: Arc<dyn UnitOfWork>,
    ) -> Self {
        Self {
            area_repository,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterAreaRequest,
    ) -> Result<RegisterAreaResponse, UseCaseError> {
        actor.require("sector:create")?;

        let area = Area::new(actor.company_id(), &request.name)?;
        if self
            .area_repository
            .name_taken(actor.company_id(), area.name(), None)
            .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(actor, "tasks.area.register", "area", area.id())
            .after(area_state(&area));
        self.unit_of_work
            .commit(Changes {
                areas: vec![Stored::New(area.clone())],
                actions: vec![action],
                ..Changes::default()
            })
            .await?;

        Ok(RegisterAreaResponse { data: area })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> RegisterAreaUseCase {
        RegisterAreaUseCase::new(world.store.clone(), world.store.clone())
    }

    fn request(name: &str) -> RegisterAreaRequest {
        RegisterAreaRequest {
            name: name.to_string(),
        }
    }

    #[tokio::test]
    async fn registers_an_area_and_records_it() {
        let world = World::new();

        let response = usecase(&world)
            .handle(&world.owner(), request(" Silos e Armazenagem "))
            .await
            .unwrap();

        assert_eq!(response.data.name(), "Silos e Armazenagem");
        assert_eq!(world.store.area(response.data.id()), Some(response.data));
        let actions = world.store.actions();
        assert_eq!(actions[0].action, "tasks.area.register");
        assert!(actions[0].personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_name_in_use_by_another_area_in_any_case_is_a_conflict() {
        let world = World::new();
        world.area("Geral");

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), request("GERAL"))
                .await,
            Err(UseCaseError::Conflict {
                code: "area_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_removed_area_frees_its_name() {
        let world = World::new();
        let mut removed = Area::new(world.company_id, "Geral").unwrap();
        removed.remove(chrono::Utc::now());
        world.store.add_area(removed);

        assert!(
            usecase(&world)
                .handle(&world.owner(), request("Geral"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn another_companys_area_never_blocks_the_name() {
        let world = World::new();
        world.area("Geral");

        let response = usecase(&world)
            .handle(&world.stranger(), request("Geral"))
            .await
            .unwrap();

        assert_ne!(response.data.company_id(), world.company_id);
    }

    #[tokio::test]
    async fn needs_sector_create() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &["sector:update"]),
                    request("Geral")
                )
                .await,
            Err(UseCaseError::Forbidden("sector:create"))
        ));
        assert!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &["sector:create"]),
                    request("Geral")
                )
                .await
                .is_ok()
        );
    }
}
