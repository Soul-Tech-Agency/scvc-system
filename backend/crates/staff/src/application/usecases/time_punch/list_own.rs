use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Actor, PageMeta, UseCaseError};

use super::{PunchLabels, PunchQuery, list_punches};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::usecases::own_employee;
use crate::enterprise::entities::time_punch::{TimePunch, not_an_employee};
use crate::enterprise::value_objects::calendar::date_of;

pub struct ListOwnTimePunchesRequest {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListOwnTimePunchesResponse {
    pub data: Vec<TimePunch>,
    pub meta: PageMeta,
    pub labels: PunchLabels,
    pub server_time: DateTime<Utc>,
}

pub struct ListOwnTimePunchesUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl ListOwnTimePunchesUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        time_punch_repository: Arc<dyn TimePunchRepository>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            employee_repository,
            time_punch_repository,
            membership_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListOwnTimePunchesRequest,
    ) -> Result<ListOwnTimePunchesResponse, UseCaseError> {
        let now = Utc::now();
        let employee = own_employee(actor, self.employee_repository.as_ref(), date_of(now))
            .await?
            .ok_or_else(not_an_employee)?;

        let found = list_punches(
            self.time_punch_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            PunchQuery {
                employee_id: Some(employee.id()),
                from: request.from,
                to: request.to,
                adjusted: None,
                page: request.page,
                per_page: request.per_page,
            },
            now,
        )
        .await?;
        Ok(ListOwnTimePunchesResponse {
            data: found.data,
            meta: found.meta,
            labels: found.labels,
            server_time: found.server_time,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, days_ago, integration, member, rule_code,
    };

    fn usecase(world: &World) -> ListOwnTimePunchesUseCase {
        ListOwnTimePunchesUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
    }

    fn request() -> ListOwnTimePunchesRequest {
        ListOwnTimePunchesRequest {
            from: None,
            to: None,
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn the_employee_sees_only_his_own_punches() {
        let world = World::new();
        let own = world.punch(&world.jose, at(days_ago(1), "07:58"));
        world.punch(&world.antonio, at(days_ago(1), "07:00"));

        let response = usecase(&world)
            .handle(&world.jose_actor(), request())
            .await
            .unwrap();

        assert_eq!(
            response
                .data
                .iter()
                .map(TimePunch::id)
                .collect::<Vec<Uuid>>(),
            [own.id()]
        );
    }

    #[tokio::test]
    async fn someone_who_is_not_a_current_employee_is_refused() {
        let world = World::new();

        for actor in [
            member(world.company_id, &["time_punch:read"]),
            integration(world.company_id, &["time_punch:read"]),
        ] {
            assert_eq!(
                rule_code(usecase(&world).handle(&actor, request()).await),
                "not_an_employee"
            );
        }
    }
}
