use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::enterprise::entities::area::Area;

pub struct GetAreaRequest {
    pub id: Uuid,
}

pub struct GetAreaResponse {
    pub data: Area,
}

pub struct GetAreaUseCase {
    area_repository: Arc<dyn AreaRepository>,
}

impl GetAreaUseCase {
    pub fn new(area_repository: Arc<dyn AreaRepository>) -> Self {
        Self { area_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetAreaRequest,
    ) -> Result<GetAreaResponse, UseCaseError> {
        actor.caller().require_user()?;
        let area = self
            .area_repository
            .find(actor.company_id(), request.id)
            .await?
            .filter(|area| !area.is_removed())
            .ok_or(UseCaseError::NotFound("area"))?;

        Ok(GetAreaResponse { data: area })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn any_member_gets_an_area_without_a_permission() {
        let world = World::new();
        let area = world.area("Geral");

        let response = GetAreaUseCase::new(world.store.clone())
            .handle(
                &world.member(world.joao, &[]),
                GetAreaRequest { id: area.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data, area);
    }

    #[tokio::test]
    async fn a_removed_area_or_another_companys_is_not_found() {
        let world = World::new();
        let area = world.area("Geral");
        let mut removed = Area::new(world.company_id, "Antiga").unwrap();
        removed.remove(chrono::Utc::now());
        world.store.add_area(removed.clone());
        let usecase = GetAreaUseCase::new(world.store.clone());

        for (actor, id) in [(world.owner(), removed.id()), (world.stranger(), area.id())] {
            assert!(matches!(
                usecase.handle(&actor, GetAreaRequest { id }).await,
                Err(UseCaseError::NotFound("area"))
            ));
        }
    }
}
