use shared_kernel::{Actor, PageMeta, UseCaseError};

use super::labels_of;
use crate::application::repositories::traits::routine_run_repository::RoutineRunFilter;
use crate::application::usecases::labels::{Labels, Lookups};
use crate::application::usecases::{page_request, responsibles};
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::person_ref::PersonRef;

pub struct ListMyRoutineRunsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListMyRoutineRunsResponse {
    pub data: Vec<RoutineRun>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListMyRoutineRunsUseCase {
    lookups: Lookups,
}

impl ListMyRoutineRunsUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMyRoutineRunsRequest,
    ) -> Result<ListMyRoutineRunsResponse, UseCaseError> {
        actor.caller().require_user()?;

        let page = page_request(request.page, request.per_page)?;
        let today = today();
        let me = responsibles::me(&self.lookups, actor, today)
            .await?
            .ok_or(UseCaseError::Forbidden("user"))?;
        let mut responsible_of = vec![PersonRef::Member(me.user_id)];
        responsible_of.extend(me.partner_id.map(PersonRef::Employee));
        let filter = RoutineRunFilter {
            today,
            routine_id: None,
            from: Some(today),
            to: Some(today),
            situation: None,
            responsible_of: Some(responsible_of),
        };
        let runs = self
            .lookups
            .runs
            .list(actor.company_id(), &filter, &page)
            .await?;

        let labels = labels_of(&self.lookups, actor, &runs.items).await?;
        Ok(ListMyRoutineRunsResponse {
            data: runs.items,
            meta: PageMeta::new(&page, runs.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, days_from_today, integration};

    async fn mine(world: &World, user_id: Uuid) -> Vec<Uuid> {
        ListMyRoutineRunsUseCase::new(world.lookups())
            .handle(
                &world.member(user_id, &[]),
                ListMyRoutineRunsRequest {
                    page: None,
                    per_page: None,
                },
            )
            .await
            .unwrap()
            .data
            .iter()
            .map(|run| run.id)
            .collect()
    }

    #[tokio::test]
    async fn only_his_runs_of_today_by_title_concluded_or_not() {
        let world = World::new();
        let area = world.area("Pátio");
        let joao = [PersonRef::Member(world.joao)];
        let varrer = world.titled_routine("Varrer o pátio", &area, &joao);
        let limpar = world.titled_routine("limpar a moega", &area, &joao);
        let pedros = world.routine(&area, &[PersonRef::Member(world.pedro)], &[]);
        world.run(&varrer, days_from_today(-1));
        world.run(&pedros, days_from_today(0));
        let varrer = world.concluded_run(&varrer, days_from_today(0), world.joao);
        let limpar = world.run(&limpar, days_from_today(0));

        assert_eq!(mine(&world, world.joao).await, [limpar.id, varrer.id]);
        assert!(mine(&world, world.ana).await.is_empty());
    }

    #[tokio::test]
    async fn an_employees_run_enters_when_his_record_is_linked_and_leaves_when_it_is_not() {
        let world = World::new();
        let area = world.area("Animais");
        let luiz = Uuid::now_v7();
        world
            .employees
            .hire(world.company_id, luiz, "Luiz", days_from_today(-90), None);
        let routine = world.routine(&area, &[PersonRef::Employee(luiz)], &[]);
        let run = world.run(&routine, days_from_today(0));

        for user_id in [world.ana, world.joao, world.pedro] {
            assert!(mine(&world, user_id).await.is_empty());
        }
        world
            .employees
            .link(world.company_id, luiz, Some(world.pedro));
        assert_eq!(mine(&world, world.pedro).await, [run.id]);
        world.employees.link(world.company_id, luiz, None);
        assert!(mine(&world, world.pedro).await.is_empty());
    }

    #[tokio::test]
    async fn a_key_has_no_runs_of_its_own() {
        let world = World::new();

        let refused = ListMyRoutineRunsUseCase::new(world.lookups())
            .handle(
                &integration(world.company_id, &["routine:read"]),
                ListMyRoutineRunsRequest {
                    page: None,
                    per_page: None,
                },
            )
            .await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("user"))));
    }
}
