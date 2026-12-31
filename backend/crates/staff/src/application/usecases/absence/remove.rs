use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{absence_action, absence_json, keep_closed_months};
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::repositories::traits::work_schedule_repository::WorkScheduleRepository;
use crate::application::usecases::work_schedule::read_for_change;

pub struct RemoveAbsenceRequest {
    pub id: Uuid,
}

pub struct RemoveAbsenceUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    work_schedule_repository: Arc<dyn WorkScheduleRepository>,
    absence_repository: Arc<dyn AbsenceRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
}

impl RemoveAbsenceUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        work_schedule_repository: Arc<dyn WorkScheduleRepository>,
        absence_repository: Arc<dyn AbsenceRepository>,
        time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
    ) -> Self {
        Self {
            employee_repository,
            work_schedule_repository,
            absence_repository,
            time_sheet_closing_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveAbsenceRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("time_punch:update")?;
        let user_id = actor.caller().require_user()?;

        let absence = self
            .absence_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("absence"))?;
        let (employee, read) = read_for_change(
            actor,
            self.employee_repository.as_ref(),
            self.work_schedule_repository.as_ref(),
            self.absence_repository.as_ref(),
            self.time_sheet_closing_repository.as_ref(),
            absence.employee_id(),
        )
        .await?;
        keep_closed_months(&absence, &read)?;

        let action = absence_action(actor, "staff.employee.absence_remove", &employee)
            .before(absence_json(&absence));
        self.absence_repository
            .remove(&absence, user_id, &read, &action)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration, member, owner, rule_code};

    async fn remove(world: &World, actor: &Actor, id: Uuid) -> Result<(), UseCaseError> {
        RemoveAbsenceUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
        )
        .handle(actor, RemoveAbsenceRequest { id })
        .await
    }

    #[tokio::test]
    async fn removes_an_absence_and_audits_what_it_was() {
        let world = World::new();
        let boss = owner(world.company_id);
        let absence = world.absence(&world.jose, "vacation", "2026-10-19", "2026-10-30");
        let another = world.absence(&world.jose, "day_off", "2026-10-17", "2026-10-17");

        remove(&world, &boss, absence.id()).await.unwrap();

        assert_eq!(world.store.absences(), [another]);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.employee.absence_remove");
        assert_eq!(action.entity_id, world.jose.id());
        assert_eq!(
            action.before,
            Some(json!({
                "absence_id": absence.id(), "employee_id": world.jose.id(),
                "kind": "vacation", "starts_on": "2026-10-19", "ends_on": "2026-10-30"
            }))
        );
        assert_eq!(action.after, None);
        assert_eq!(action.personal_fields, ["/kind", "/starts_on", "/ends_on"]);
        assert_eq!(action.read_permission.as_deref(), Some("time_punch:read"));
        assert!(matches!(
            remove(&world, &boss, absence.id()).await,
            Err(UseCaseError::NotFound("absence"))
        ));
    }

    #[tokio::test]
    async fn keeps_an_absence_with_a_day_in_a_closed_month() {
        let world = World::new();
        let absence = world.absence(&world.jose, "vacation", "2025-09-25", "2025-10-05");
        world.close_month(&world.jose, "2025-09");

        let refused = remove(&world, &owner(world.company_id), absence.id()).await;

        assert_eq!(rule_code(refused), "month_closed");
        assert_eq!(world.store.absences(), [absence]);
    }

    #[tokio::test]
    async fn only_a_person_with_time_punch_update_of_the_company_removes_it() {
        let world = World::new();
        let absence = world.absence(&world.jose, "vacation", "2026-10-19", "2026-10-30");

        for actor in [
            member(world.company_id, &["time_punch:read"]),
            world.jose_actor(),
        ] {
            assert!(matches!(
                remove(&world, &actor, absence.id()).await,
                Err(UseCaseError::Forbidden("time_punch:update"))
            ));
        }
        let key = integration(world.company_id, &["time_punch:update"]);
        assert!(matches!(
            remove(&world, &key, absence.id()).await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(matches!(
            remove(&world, &owner(Uuid::now_v7()), absence.id()).await,
            Err(UseCaseError::NotFound("absence"))
        ));
        assert_eq!(world.store.absences(), [absence]);
    }
}
