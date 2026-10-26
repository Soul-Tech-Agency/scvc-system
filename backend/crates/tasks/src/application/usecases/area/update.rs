use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{area_state, name_in_use};
use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::enterprise::entities::area::Area;

pub struct UpdateAreaRequest {
    pub id: Uuid,
    pub name: Option<String>,
}

pub struct UpdateAreaResponse {
    pub data: Area,
}

pub struct UpdateAreaUseCase {
    area_repository: Arc<dyn AreaRepository>,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl UpdateAreaUseCase {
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
        request: UpdateAreaRequest,
    ) -> Result<UpdateAreaResponse, UseCaseError> {
        actor.require("sector:update")?;

        let before = self
            .area_repository
            .find(actor.company_id(), request.id)
            .await?
            .filter(|area| !area.is_removed())
            .ok_or(UseCaseError::NotFound("area"))?;
        let mut area = before.clone();
        if let Some(name) = request.name.as_deref() {
            area.rename(name)?;
        }
        if area == before {
            return Ok(UpdateAreaResponse { data: area });
        }
        if self
            .area_repository
            .name_taken(actor.company_id(), area.name(), Some(area.id()))
            .await?
        {
            return Err(name_in_use());
        }

        let action = ActionPerformed::new(actor, "tasks.area.update", "area", area.id())
            .before(area_state(&before))
            .after(area_state(&area));
        self.unit_of_work
            .commit(Changes {
                areas: vec![Stored::Changed(area.clone())],
                actions: vec![action],
                ..Changes::default()
            })
            .await?;

        Ok(UpdateAreaResponse { data: area })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> UpdateAreaUseCase {
        UpdateAreaUseCase::new(world.store.clone(), world.store.clone())
    }

    fn rename(id: Uuid, name: &str) -> UpdateAreaRequest {
        UpdateAreaRequest {
            id,
            name: Some(name.to_string()),
        }
    }

    #[tokio::test]
    async fn renames_the_area_with_its_before_and_after() {
        let world = World::new();
        let area = world.area("Patio");

        let response = usecase(&world)
            .handle(&world.owner(), rename(area.id(), "Pátio e Limpeza"))
            .await
            .unwrap();

        assert_eq!(response.data.name(), "Pátio e Limpeza");
        assert_eq!(
            world.store.area(area.id()).unwrap().name(),
            "Pátio e Limpeza"
        );
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "tasks.area.update");
        assert_eq!(action.before.as_ref().unwrap()["name"], "Patio");
    }

    #[tokio::test]
    async fn the_same_name_writes_nothing() {
        let world = World::new();
        let area = world.area("Geral");

        usecase(&world)
            .handle(&world.owner(), rename(area.id(), " Geral "))
            .await
            .unwrap();

        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_name_of_another_area_is_a_conflict_but_its_own_in_another_case_is_not() {
        let world = World::new();
        world.area("Geral");
        let area = world.area("Escritório");

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), rename(area.id(), "geral"))
                .await,
            Err(UseCaseError::Conflict {
                code: "area_name_in_use",
                ..
            })
        ));
        assert!(
            usecase(&world)
                .handle(&world.owner(), rename(area.id(), "ESCRITÓRIO"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn needs_sector_update_and_an_area_of_the_company() {
        let world = World::new();
        let area = world.area("Geral");

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &["sector:create"]),
                    rename(area.id(), "Nova")
                )
                .await,
            Err(UseCaseError::Forbidden("sector:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&world.stranger(), rename(area.id(), "Nova"))
                .await,
            Err(UseCaseError::NotFound("area"))
        ));
    }
}
