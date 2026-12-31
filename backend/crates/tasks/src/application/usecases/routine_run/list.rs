use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::labels_of;
use crate::application::repositories::traits::routine_run_repository::RoutineRunFilter;
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::{page_request, responsibles};
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::run_situation::RunSituation;

pub struct ListRoutineRunsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub routine_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub situation: Option<RunSituation>,
    pub responsible_id: Option<Uuid>,
    pub responsible_employee: bool,
}

pub struct ListRoutineRunsResponse {
    pub data: Vec<RoutineRun>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListRoutineRunsUseCase {
    lookups: Lookups,
}

impl ListRoutineRunsUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRoutineRunsRequest,
    ) -> Result<ListRoutineRunsResponse, UseCaseError> {
        actor.require("routine:read")?;

        let page = page_request(request.page, request.per_page)?;
        let today = today();
        let filter = RoutineRunFilter {
            today,
            routine_id: request.routine_id,
            from: request.from,
            to: request.to,
            situation: request.situation,
            responsible_of: responsibles::sent_person(
                &self.lookups,
                actor.company_id(),
                request.responsible_id,
                request.responsible_employee,
                today,
            )
            .await?,
        };
        let runs = self
            .lookups
            .runs
            .list(actor.company_id(), &filter, &page)
            .await?;

        let labels = labels_of(&self.lookups, actor, &runs.items).await?;
        Ok(ListRoutineRunsResponse {
            data: runs.items,
            meta: PageMeta::new(&page, runs.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today, integration};
    use crate::enterprise::value_objects::person_ref::PersonRef;

    fn request() -> ListRoutineRunsRequest {
        ListRoutineRunsRequest {
            page: None,
            per_page: None,
            routine_id: None,
            from: None,
            to: None,
            situation: None,
            responsible_id: None,
            responsible_employee: false,
        }
    }

    async fn ids(world: &World, request: ListRoutineRunsRequest) -> Vec<Uuid> {
        ListRoutineRunsUseCase::new(world.lookups())
            .handle(&world.member(world.ana, &["routine:read"]), request)
            .await
            .unwrap()
            .data
            .iter()
            .map(|run| run.id)
            .collect()
    }

    #[tokio::test]
    async fn the_latest_day_comes_first_then_the_title() {
        let world = World::new();
        let area = world.area("Pátio");
        let joao = [PersonRef::Member(world.joao)];
        let varrer = world.titled_routine("Varrer o pátio", &area, &joao);
        let limpar = world.titled_routine("limpar a moega", &area, &joao);
        let yesterday = world.run(&limpar, days_from_today(-1));
        let varrer = world.run(&varrer, days_from_today(0));
        let limpar = world.run(&limpar, days_from_today(0));

        assert_eq!(
            ids(&world, request()).await,
            [limpar.id, varrer.id, yesterday.id]
        );
    }

    #[tokio::test]
    async fn filters_by_situation_day_routine_and_person() {
        let world = World::new();
        let area = world.area("Animais");
        let luiz = Uuid::now_v7();
        world
            .employees
            .hire(world.company_id, luiz, "Luiz", days_from_today(-90), None);
        let joaos = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        let luizs = world.routine(&area, &[PersonRef::Employee(luiz)], &[]);
        let done = world.concluded_run(&joaos, days_from_today(-2), world.joao);
        let not_done = world.run(&joaos, days_from_today(-1));
        let pending = world.run(&luizs, days_from_today(0));
        let with = |situation: RunSituation| ListRoutineRunsRequest {
            situation: Some(situation),
            ..request()
        };

        assert_eq!(ids(&world, with(RunSituation::Done)).await, [done.id]);
        assert_eq!(
            ids(&world, with(RunSituation::NotDone)).await,
            [not_done.id]
        );
        assert_eq!(ids(&world, with(RunSituation::Pending)).await, [pending.id]);
        assert_eq!(
            ids(
                &world,
                ListRoutineRunsRequest {
                    from: Some(days_from_today(-1)),
                    to: Some(days_from_today(-1)),
                    ..request()
                }
            )
            .await,
            [not_done.id]
        );
        assert_eq!(
            ids(
                &world,
                ListRoutineRunsRequest {
                    routine_id: Some(luizs.id()),
                    ..request()
                }
            )
            .await,
            [pending.id]
        );
        assert_eq!(
            ids(
                &world,
                ListRoutineRunsRequest {
                    responsible_id: Some(luiz),
                    responsible_employee: true,
                    ..request()
                }
            )
            .await,
            [pending.id]
        );
        assert_eq!(
            ids(
                &world,
                ListRoutineRunsRequest {
                    responsible_id: Some(world.joao),
                    ..request()
                }
            )
            .await,
            [not_done.id, done.id]
        );
    }

    #[tokio::test]
    async fn needs_the_permission_and_shows_only_its_company() {
        let world = World::new();
        let area = world.area("Animais");
        let routine = world.routine(&area, &[PersonRef::Member(world.joao)], &[]);
        world.run(&routine, days_from_today(0));
        let usecase = ListRoutineRunsUseCase::new(world.lookups());

        let responsible = usecase
            .handle(&world.member(world.joao, &[]), request())
            .await;
        let key = usecase
            .handle(&integration(world.company_id, &["routine:read"]), request())
            .await
            .unwrap();
        let stranger = usecase.handle(&world.stranger(), request()).await.unwrap();

        assert!(matches!(
            responsible,
            Err(UseCaseError::Forbidden("routine:read"))
        ));
        assert_eq!(key.data.len(), 1);
        assert!(stranger.data.is_empty());
    }
}
