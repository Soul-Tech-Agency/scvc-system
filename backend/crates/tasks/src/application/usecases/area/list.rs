use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, UseCaseError};

use crate::application::repositories::traits::area_repository::AreaRepository;
use crate::application::usecases::page_request;
use crate::enterprise::entities::area::Area;

pub struct ListAreasRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub include_removed: bool,
}

pub struct ListAreasResponse {
    pub data: Vec<Area>,
    pub meta: PageMeta,
}

pub struct ListAreasUseCase {
    area_repository: Arc<dyn AreaRepository>,
}

impl ListAreasUseCase {
    pub fn new(area_repository: Arc<dyn AreaRepository>) -> Self {
        Self { area_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAreasRequest,
    ) -> Result<ListAreasResponse, UseCaseError> {
        actor.caller().require_user()?;
        let page = page_request(request.page, request.per_page)?;

        let areas = self
            .area_repository
            .list(actor.company_id(), request.include_removed, &page)
            .await?;

        Ok(ListAreasResponse {
            data: areas.items,
            meta: PageMeta::new(&page, areas.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn request(include_removed: bool) -> ListAreasRequest {
        ListAreasRequest {
            page: None,
            per_page: None,
            include_removed,
        }
    }

    #[tokio::test]
    async fn lists_the_companys_areas_by_name_and_only_the_removed_ones_on_request() {
        let world = World::new();
        let silos = world.area("Silos e Armazenagem");
        let balanca = world.area("Balança e Recepção");
        let mut removed = Area::new(world.company_id, "Antiga").unwrap();
        removed.remove(chrono::Utc::now());
        world.store.add_area(removed.clone());
        World::new().area("Outra companhia");
        let usecase = ListAreasUseCase::new(world.store.clone());

        let active = usecase
            .handle(&world.member(world.joao, &[]), request(false))
            .await
            .unwrap();
        let all = usecase.handle(&world.owner(), request(true)).await.unwrap();

        assert_eq!(active.data, [balanca.clone(), silos.clone()]);
        assert_eq!(active.meta.total, 2);
        assert_eq!(all.data, [removed, balanca, silos]);
    }

    #[tokio::test]
    async fn an_invalid_page_is_invalid() {
        let world = World::new();

        assert!(matches!(
            ListAreasUseCase::new(world.store.clone())
                .handle(
                    &world.owner(),
                    ListAreasRequest {
                        page: Some(0),
                        per_page: None,
                        include_removed: false
                    }
                )
                .await,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "page",
                ..
            }))
        ));
    }
}
