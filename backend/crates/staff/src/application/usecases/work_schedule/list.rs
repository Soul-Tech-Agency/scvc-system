use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::work_schedule_repository::WorkScheduleRepository;
use crate::application::usecases::{require_or_hide, today};
use crate::enterprise::entities::work_schedule::WorkSchedule;

pub struct ListWorkSchedulesRequest {
    pub employee_id: Uuid,
}

pub struct ListWorkSchedulesResponse {
    pub data: Vec<WorkSchedule>,
}

pub struct ListWorkSchedulesUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    work_schedule_repository: Arc<dyn WorkScheduleRepository>,
}

impl ListWorkSchedulesUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        work_schedule_repository: Arc<dyn WorkScheduleRepository>,
    ) -> Self {
        Self {
            employee_repository,
            work_schedule_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListWorkSchedulesRequest,
    ) -> Result<ListWorkSchedulesResponse, UseCaseError> {
        require_or_hide(
            actor,
            "time_punch:read",
            self.employee_repository.as_ref(),
            today(),
        )
        .await?;

        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let mut data = self
            .work_schedule_repository
            .of_employees(actor.company_id(), &[employee.id()])
            .await?;
        data.reverse();
        Ok(ListWorkSchedulesResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        FULL_WEEK, World, date, integration, member, owner,
    };

    async fn list(
        world: &World,
        actor: &Actor,
        employee_id: Uuid,
    ) -> Result<Vec<WorkSchedule>, UseCaseError> {
        ListWorkSchedulesUseCase::new(world.store.clone(), world.store.clone())
            .handle(actor, ListWorkSchedulesRequest { employee_id })
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn lists_his_schedules_newest_first() {
        let world = World::new();
        world.schedule(&world.jose, "2026-10-01", FULL_WEEK);
        world.schedule(&world.jose, "2026-11-01", [0; 7]);
        world.schedule(&world.maria, "2026-12-01", FULL_WEEK);

        let listed = list(&world, &owner(world.company_id), world.jose.id())
            .await
            .unwrap();

        let days: Vec<_> = listed.iter().map(WorkSchedule::starts_on).collect();
        assert_eq!(days, [date("2026-11-01"), date("2026-10-01")]);
        assert_eq!(listed[1].minutes(), FULL_WEEK);
    }

    #[tokio::test]
    async fn requires_time_punch_read_and_hides_the_others_from_an_employee() {
        let world = World::new();
        let maria = world.maria.id();

        assert!(
            list(&world, &world.manager(&["time_punch:read"]), maria)
                .await
                .is_ok()
        );
        assert!(
            list(
                &world,
                &integration(world.company_id, &["time_punch:read"]),
                maria
            )
            .await
            .is_ok()
        );
        assert!(matches!(
            list(
                &world,
                &member(world.company_id, &["time_punch:update"]),
                maria
            )
            .await,
            Err(UseCaseError::Forbidden("time_punch:read"))
        ));
        assert!(matches!(
            list(&world, &world.jose_actor(), maria).await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }

    #[tokio::test]
    async fn an_employee_of_another_company_is_not_found() {
        let world = World::new();
        world.schedule(&world.jose, "2026-10-01", FULL_WEEK);

        assert!(matches!(
            list(&world, &owner(Uuid::now_v7()), world.jose.id()).await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }
}
