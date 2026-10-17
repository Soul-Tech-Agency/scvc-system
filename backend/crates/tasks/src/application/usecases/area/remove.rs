use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::area_state;
use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::application::repositories::traits::sector_repository::SectorRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::enterprise::entities::area::Area;

pub struct RemoveAreaRequest {
    pub id: Uuid,
}

pub struct RemoveAreaResponse {
    pub data: Area,
}

pub struct RemoveAreaUseCase {
    area_repository: Arc<dyn AreaRepository>,
    sector_repository: Arc<dyn SectorRepository>,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl RemoveAreaUseCase {
    pub fn new(
        area_repository: Arc<dyn AreaRepository>,
        sector_repository: Arc<dyn SectorRepository>,
        unit_of_work: Arc<dyn UnitOfWork>,
    ) -> Self {
        Self {
            area_repository,
            sector_repository,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveAreaRequest,
    ) -> Result<RemoveAreaResponse, UseCaseError> {
        actor.require("sector:delete")?;

        let before = self
            .area_repository
            .find(actor.company_id(), request.id)
            .await?
            .filter(|area| !area.is_removed())
            .ok_or(UseCaseError::NotFound("area"))?;
        if self
            .sector_repository
            .has_active_in_area(actor.company_id(), before.id())
            .await?
        {
            return Err(DomainError::Rule {
                code: "area_in_use",
                message: "Esta área tem setores ativos. Desative os setores antes.".to_string(),
            }
            .into());
        }
        let mut area = before.clone();
        area.remove(Utc::now());

        let action = ActionPerformed::new(actor, "tasks.area.remove", "area", area.id())
            .before(area_state(&before))
            .after(area_state(&area));
        self.unit_of_work
            .commit(Changes {
                areas: vec![Stored::Changed(area.clone())],
                actions: vec![action],
                ..Changes::default()
            })
            .await?;

        Ok(RemoveAreaResponse { data: area })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> RemoveAreaUseCase {
        RemoveAreaUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
        )
    }

    #[tokio::test]
    async fn removes_an_area_without_active_sectors_and_keeps_its_tasks() {
        let world = World::new();
        let area = world.area("Geral");
        let task = world.task(&area, &[world.joao]);

        let response = usecase(&world)
            .handle(&world.owner(), RemoveAreaRequest { id: area.id() })
            .await
            .unwrap();

        assert!(response.data.is_removed());
        assert!(world.store.area(area.id()).unwrap().is_removed());
        assert_eq!(world.store.task(task.id()).unwrap().area_id(), area.id());
        assert_eq!(world.store.actions()[0].action, "tasks.area.remove");
    }

    #[tokio::test]
    async fn an_area_with_active_sectors_is_in_use() {
        let world = World::new();
        let area = world.area("Barracão");
        world.sector(&area, "Oficina", 7, &[]);

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), RemoveAreaRequest { id: area.id() })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "area_in_use",
                ..
            }))
        ));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn needs_sector_delete() {
        let world = World::new();
        let area = world.area("Geral");

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &["sector:update"]),
                    RemoveAreaRequest { id: area.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("sector:delete"))
        ));
    }

    #[tokio::test]
    async fn an_area_already_removed_is_not_found() {
        let world = World::new();
        let area = world.area("Geral");
        usecase(&world)
            .handle(&world.owner(), RemoveAreaRequest { id: area.id() })
            .await
            .unwrap();

        assert!(matches!(
            usecase(&world)
                .handle(&world.owner(), RemoveAreaRequest { id: area.id() })
                .await,
            Err(UseCaseError::NotFound("area"))
        ));
    }
}
