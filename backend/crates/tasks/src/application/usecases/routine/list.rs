use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::labels_of;
use crate::application::repositories::traits::routine_repository::RoutineFilter;
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::{page_request, responsibles};
use crate::enterprise::entities::routine::Routine;
use crate::enterprise::value_objects::brasilia::today;

pub struct ListRoutinesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub area_id: Option<Uuid>,
    pub sector_id: Option<Uuid>,
    pub responsible_id: Option<Uuid>,
    pub responsible_employee: bool,
    pub include_removed: bool,
}

pub struct ListRoutinesResponse {
    pub data: Vec<Routine>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListRoutinesUseCase {
    lookups: Lookups,
}

impl ListRoutinesUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRoutinesRequest,
    ) -> Result<ListRoutinesResponse, UseCaseError> {
        actor.require("routine:read")?;

        let page = page_request(request.page, request.per_page)?;
        let filter = RoutineFilter {
            area_id: request.area_id,
            sector_id: request.sector_id,
            responsible_of: responsibles::sent_person(
                &self.lookups,
                actor.company_id(),
                request.responsible_id,
                request.responsible_employee,
                today(),
            )
            .await?,
            include_removed: request.include_removed,
        };
        let routines = self
            .lookups
            .routines
            .list(actor.company_id(), &filter, &page)
            .await?;

        let labels = labels_of(&self.lookups, actor, &routines.items).await?;
        Ok(ListRoutinesResponse {
            data: routines.items,
            meta: PageMeta::new(&page, routines.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today, integration};
    use crate::enterprise::value_objects::person_ref::PersonRef;

    fn request() -> ListRoutinesRequest {
        ListRoutinesRequest {
            page: None,
            per_page: None,
            area_id: None,
            sector_id: None,
            responsible_id: None,
            responsible_employee: false,
            include_removed: false,
        }
    }

    async fn ids(world: &World, request: ListRoutinesRequest) -> Vec<Uuid> {
        ListRoutinesUseCase::new(world.lookups())
            .handle(&world.owner(), request)
            .await
            .unwrap()
            .data
            .iter()
            .map(Routine::id)
            .collect()
    }

    #[tokio::test]
    async fn lists_by_title_without_the_removed_ones_unless_asked() {
        let world = World::new();
        let area = world.area("Animais");
        let joao = [PersonRef::Member(world.joao)];
        let varrer = world.titled_routine("varrer o pátio", &area, &joao);
        let limpar = world.titled_routine("Limpar a moega", &area, &joao);
        let removed = world.removed_routine(&area, &joao);

        assert_eq!(ids(&world, request()).await, [limpar.id(), varrer.id()]);
        assert_eq!(
            ids(
                &world,
                ListRoutinesRequest {
                    include_removed: true,
                    ..request()
                }
            )
            .await,
            [limpar.id(), removed.id(), varrer.id()]
        );
    }

    #[tokio::test]
    async fn filters_by_area_and_by_person_with_or_without_login() {
        let world = World::new();
        let (animais, patio) = (world.area("Animais"), world.area("Pátio"));
        let (luiz, pedro) = (Uuid::now_v7(), Uuid::now_v7());
        for (partner_id, name, user_id) in
            [(luiz, "Luiz", None), (pedro, "Pedro", Some(world.pedro))]
        {
            world.employees.hire(
                world.company_id,
                partner_id,
                name,
                days_from_today(-90),
                user_id,
            );
        }
        let joaos = world.routine(&animais, &[PersonRef::Member(world.joao)], &[]);
        let luizs = world.routine(&patio, &[PersonRef::Employee(luiz)], &[]);
        let pedros = world.titled_routine("Varrer", &animais, &[PersonRef::Employee(pedro)]);
        let of = |id: Uuid, employee: bool| ListRoutinesRequest {
            responsible_id: Some(id),
            responsible_employee: employee,
            ..request()
        };

        assert_eq!(
            ids(
                &world,
                ListRoutinesRequest {
                    area_id: Some(patio.id()),
                    ..request()
                }
            )
            .await,
            [luizs.id()]
        );
        assert_eq!(ids(&world, of(world.joao, false)).await, [joaos.id()]);
        assert_eq!(ids(&world, of(luiz, true)).await, [luizs.id()]);
        assert!(ids(&world, of(luiz, false)).await.is_empty());
        for of_pedro in [of(world.pedro, false), of(pedro, true)] {
            assert_eq!(ids(&world, of_pedro).await, [pedros.id()]);
        }
    }

    #[tokio::test]
    async fn needs_the_permission_and_shows_only_its_company() {
        let world = World::new();
        let area = world.area("Animais");
        world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        let usecase = ListRoutinesUseCase::new(world.lookups());

        let refused = usecase
            .handle(&integration(world.company_id, &["task:read"]), request())
            .await;
        let stranger = usecase.handle(&world.stranger(), request()).await.unwrap();

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("routine:read"))
        ));
        assert!(stranger.data.is_empty());
        assert_eq!(stranger.meta.total, 0);
    }
}
