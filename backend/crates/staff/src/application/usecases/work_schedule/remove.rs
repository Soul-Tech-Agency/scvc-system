use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    keep_closed_months, only_what_was_seen, read_for_change, schedule_action, schedule_json,
};
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::repositories::traits::work_schedule_repository::WorkScheduleRepository;

pub struct RemoveWorkScheduleRequest {
    pub employee_id: Uuid,
    pub starts_on: NaiveDate,
    /// The `saved_at` of the schedule as it was read, when it was said.
    pub seen: Option<DateTime<Utc>>,
}

pub struct RemoveWorkScheduleUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    work_schedule_repository: Arc<dyn WorkScheduleRepository>,
    absence_repository: Arc<dyn AbsenceRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
}

impl RemoveWorkScheduleUseCase {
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
        request: RemoveWorkScheduleRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("time_punch:update")?;
        let user_id = actor.caller().require_user()?;

        let (employee, read) = read_for_change(
            actor,
            self.employee_repository.as_ref(),
            self.work_schedule_repository.as_ref(),
            self.absence_repository.as_ref(),
            self.time_sheet_closing_repository.as_ref(),
            request.employee_id,
        )
        .await?;
        let (removed, after): (Vec<_>, Vec<_>) = read
            .schedules
            .iter()
            .cloned()
            .partition(|stored| stored.starts_on() == request.starts_on);
        let removed = removed
            .first()
            .ok_or(UseCaseError::NotFound("work_schedule"))?;
        only_what_was_seen(Some(removed), request.seen.map(Some))?;
        keep_closed_months(&employee, &read, after)?;

        let action = schedule_action(actor, "staff.employee.work_schedule_remove", &employee)
            .before(schedule_json(removed));
        self.work_schedule_repository
            .remove(removed, user_id, &read, &action)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::RepositoryError;

    use super::*;
    use crate::application::usecases::fixtures::{
        FULL_WEEK, World, date, integration, member, owner, rule_code,
    };

    async fn remove(world: &World, actor: &Actor, starts_on: &str) -> Result<(), UseCaseError> {
        remove_the_seen(world, actor, starts_on, None).await
    }

    async fn remove_the_seen(
        world: &World,
        actor: &Actor,
        starts_on: &str,
        seen: Option<DateTime<Utc>>,
    ) -> Result<(), UseCaseError> {
        RemoveWorkScheduleUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
        )
        .handle(
            actor,
            RemoveWorkScheduleRequest {
                employee_id: world.jose.id(),
                starts_on: date(starts_on),
                seen,
            },
        )
        .await
    }

    #[tokio::test]
    async fn removes_a_schedule_and_audits_what_it_was() {
        let world = World::new();
        let first = world.schedule(&world.jose, "2026-10-01", FULL_WEEK);
        world.schedule(&world.jose, "2026-11-01", [0; 7]);

        remove(&world, &owner(world.company_id), "2026-11-01")
            .await
            .unwrap();

        assert_eq!(world.store.schedules(), [first]);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.employee.work_schedule_remove");
        assert_eq!(
            action.before,
            Some(json!({
                "employee_id": world.jose.id(), "starts_on": "2026-11-01",
                "minutes": [0, 0, 0, 0, 0, 0, 0]
            }))
        );
        assert_eq!(action.after, None);
        assert_eq!(action.personal_fields, ["/starts_on", "/minutes"]);
        assert_eq!(action.read_permission.as_deref(), Some("time_punch:read"));
    }

    #[tokio::test]
    async fn removes_only_the_schedule_that_was_read_when_it_says_which_one() {
        let world = World::new();
        let boss = owner(world.company_id);
        let read = world
            .schedule(&world.jose, "2026-10-01", FULL_WEEK)
            .saved_at();

        let another = Some(read - chrono::Duration::seconds(1));
        let refused = remove_the_seen(&world, &boss, "2026-10-01", another).await;
        let kept = world.store.schedules().len();
        let accepted = remove_the_seen(&world, &boss, "2026-10-01", Some(read)).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert_eq!(kept, 1);
        assert!(accepted.is_ok());
        assert!(world.store.schedules().is_empty());
    }

    #[tokio::test]
    async fn a_day_without_a_schedule_is_not_found() {
        let world = World::new();
        world.schedule(&world.jose, "2026-10-01", FULL_WEEK);
        world.schedule(&world.maria, "2026-10-02", FULL_WEEK);

        assert!(matches!(
            remove(&world, &owner(world.company_id), "2026-10-02").await,
            Err(UseCaseError::NotFound("work_schedule"))
        ));
    }

    #[tokio::test]
    async fn keeps_the_schedule_of_a_closed_month_and_removes_one_that_touches_none() {
        let world = World::new();
        let boss = owner(world.company_id);
        world.schedule(&world.jose, "2025-08-01", FULL_WEEK);
        world.schedule(&world.jose, "2025-10-01", [0; 7]);
        world.close_month(&world.jose, "2025-09");

        let refused = remove(&world, &boss, "2025-08-01").await;
        let accepted = remove(&world, &boss, "2025-10-01").await;

        assert_eq!(rule_code(refused), "month_closed");
        assert!(accepted.is_ok());
        assert_eq!(world.store.schedules().len(), 1);
    }

    #[tokio::test]
    async fn only_a_person_with_time_punch_update_of_the_company_removes_it() {
        let world = World::new();
        world.schedule(&world.jose, "2026-10-01", FULL_WEEK);

        assert!(matches!(
            remove(
                &world,
                &member(world.company_id, &["time_punch:read"]),
                "2026-10-01"
            )
            .await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(matches!(
            remove(
                &world,
                &integration(world.company_id, &["time_punch:update"]),
                "2026-10-01"
            )
            .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(matches!(
            remove(&world, &owner(Uuid::now_v7()), "2026-10-01").await,
            Err(UseCaseError::NotFound("employee"))
        ));
        assert_eq!(world.store.schedules().len(), 1);
    }
}
