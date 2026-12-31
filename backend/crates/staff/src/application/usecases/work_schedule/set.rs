use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{keep_closed_months, only_registered, read_for_change, schedule_action, schedule_json};
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::repositories::traits::work_schedule_repository::WorkScheduleRepository;
use crate::enterprise::entities::work_schedule::WorkSchedule;

pub struct SetWorkScheduleRequest {
    pub employee_id: Uuid,
    pub starts_on: NaiveDate,
    /// From Monday to Sunday.
    pub minutes: Vec<i32>,
}

pub struct SetWorkScheduleResponse {
    pub data: WorkSchedule,
}

pub struct SetWorkScheduleUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    work_schedule_repository: Arc<dyn WorkScheduleRepository>,
    absence_repository: Arc<dyn AbsenceRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
}

impl SetWorkScheduleUseCase {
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
        request: SetWorkScheduleRequest,
    ) -> Result<SetWorkScheduleResponse, UseCaseError> {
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
        only_registered(&employee)?;
        let schedule = WorkSchedule::new(
            employee.company_id(),
            employee.id(),
            request.starts_on,
            &request.minutes,
        )?;
        let (replaced, mut after): (Vec<_>, Vec<_>) = read
            .schedules
            .iter()
            .cloned()
            .partition(|stored| stored.starts_on() == schedule.starts_on());
        let replaced = replaced.first();
        if replaced == Some(&schedule) {
            return Ok(SetWorkScheduleResponse { data: schedule });
        }
        after.push(schedule.clone());
        keep_closed_months(&employee, &read, after)?;

        let action = schedule_action(actor, "staff.employee.work_schedule_set", &employee)
            .after(schedule_json(&schedule));
        let action = match replaced {
            Some(replaced) => action.before(schedule_json(replaced)),
            None => action,
        };
        self.work_schedule_repository
            .save(&schedule, user_id, &read, &action)
            .await?;
        Ok(SetWorkScheduleResponse { data: schedule })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{
        FULL_WEEK, World, date, integration, invalid_field, member, owner, rule_code,
    };
    use crate::enterprise::entities::employee::Employee;

    const SHORT_WEEK: [i32; 7] = [450, 450, 450, 450, 450, 240, 0];

    async fn set(
        world: &World,
        actor: &Actor,
        employee: &Employee,
        starts_on: &str,
        minutes: &[i32],
    ) -> Result<WorkSchedule, UseCaseError> {
        SetWorkScheduleUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
        )
        .handle(
            actor,
            SetWorkScheduleRequest {
                employee_id: employee.id(),
                starts_on: date(starts_on),
                minutes: minutes.to_vec(),
            },
        )
        .await
        .map(|response| response.data)
    }

    #[tokio::test]
    async fn sets_and_corrects_a_schedule_and_audits_both() {
        let world = World::new();
        let boss = owner(world.company_id);

        set(&world, &boss, &world.jose, "2026-10-01", &FULL_WEEK)
            .await
            .unwrap();
        let corrected = set(&world, &boss, &world.jose, "2026-10-01", &SHORT_WEEK)
            .await
            .unwrap();

        assert_eq!(corrected.minutes(), SHORT_WEEK);
        assert_eq!(world.store.schedules(), [corrected]);
        let actions = world.store.actions();
        let state = |minutes: [i32; 7]| {
            Some(json!({
                "employee_id": world.jose.id(), "starts_on": "2026-10-01", "minutes": minutes
            }))
        };
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].before, None);
        assert_eq!(actions[0].after, state(FULL_WEEK));
        assert_eq!(actions[1].before, state(FULL_WEEK));
        assert_eq!(actions[1].after, state(SHORT_WEEK));
        for action in actions {
            assert_eq!(action.action, "staff.employee.work_schedule_set");
            assert_eq!(action.entity_id, world.jose.id());
            assert_eq!(action.personal_fields, ["/starts_on", "/minutes"]);
            assert_eq!(action.read_permission.as_deref(), Some("time_punch:read"));
            assert!(action.subject_ids.contains(&world.jose_user));
        }
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn the_same_schedule_again_writes_nothing() {
        let world = World::new();
        world.schedule(&world.jose, "2026-10-01", FULL_WEEK);

        let same = set(
            &world,
            &owner(world.company_id),
            &world.jose,
            "2026-10-01",
            &FULL_WEEK,
        )
        .await
        .unwrap();

        assert_eq!(same.starts_on(), date("2026-10-01"));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_a_day_laborer_and_hours_out_of_0_to_24() {
        let world = World::new();
        let boss = owner(world.company_id);

        let day_laborer = set(&world, &boss, &world.antonio, "2026-10-01", &FULL_WEEK).await;
        let long_day = set(
            &world,
            &boss,
            &world.jose,
            "2026-10-01",
            &[1441, 0, 0, 0, 0, 0, 0],
        )
        .await;

        assert_eq!(rule_code(day_laborer), "only_registered");
        assert_eq!(invalid_field(long_day), "minutes");
        assert!(world.store.schedules().is_empty());
    }

    #[tokio::test]
    async fn rejects_what_would_change_a_closed_month_and_says_from_which_day_it_can_start() {
        let world = World::new();
        let boss = owner(world.company_id);
        world.schedule(&world.jose, "2025-08-01", FULL_WEEK);
        world.close_month(&world.jose, "2025-08");
        world.close_month(&world.jose, "2025-09");

        for starts_on in ["2025-08-01", "2025-08-15", "2025-09-29"] {
            let Err(UseCaseError::Domain(DomainError::Rule { code, message })) =
                set(&world, &boss, &world.jose, starts_on, &SHORT_WEEK).await
            else {
                panic!("expected a rule for {starts_on}");
            };
            assert_eq!(code, "month_closed");
            assert_eq!(
                message,
                "O ponto de 09/2025 já está fechado, e este horário mudaria esse mês. \
                 Comece em 01/10/2025 ou peça ao dono para reabrir o mês."
            );
        }
        assert!(
            set(&world, &boss, &world.jose, "2025-10-01", &SHORT_WEEK)
                .await
                .is_ok()
        );
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn the_day_it_can_start_comes_after_every_closed_month() {
        let world = World::new();
        world.schedule(&world.jose, "2025-09-01", FULL_WEEK);
        world.close_month(&world.jose, "2025-08");
        world.close_month(&world.jose, "2025-09");

        let refused = set(
            &world,
            &owner(world.company_id),
            &world.jose,
            "2025-08-15",
            &FULL_WEEK,
        )
        .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule { message, .. }))
                if message.starts_with("O ponto de 08/2025")
                    && message.contains("Comece em 01/10/2025")
        ));
    }

    #[tokio::test]
    async fn accepts_a_day_in_a_closed_month_that_changes_none_of_its_days() {
        let world = World::new();
        world.schedule(&world.jose, "2025-08-01", FULL_WEEK);
        world.close_month(&world.jose, "2025-09");

        let accepted = set(
            &world,
            &owner(world.company_id),
            &world.jose,
            "2025-09-15",
            &FULL_WEEK,
        )
        .await;

        assert!(accepted.is_ok());
    }

    #[tokio::test]
    async fn accepts_a_schedule_that_changes_only_vacation_days_of_a_closed_month() {
        let world = World::new();
        let boss = owner(world.company_id);
        world.schedule(&world.jose, "2025-08-01", FULL_WEEK);
        world.absence(&world.jose, "vacation", "2025-09-15", "2025-09-30");
        world.close_month(&world.jose, "2025-09");

        let on_vacation = set(&world, &boss, &world.jose, "2025-09-15", &SHORT_WEEK).await;
        let before_it = set(&world, &boss, &world.jose, "2025-09-12", &SHORT_WEEK).await;

        assert!(on_vacation.is_ok());
        assert_eq!(rule_code(before_it), "month_closed");
    }

    #[tokio::test]
    async fn only_a_person_with_time_punch_update_sets_it() {
        let world = &World::new();
        let of = |actor: Actor| async move {
            set(world, &actor, &world.jose, "2026-10-01", &FULL_WEEK).await
        };

        assert!(of(world.manager(&["time_punch:update"])).await.is_ok());
        assert!(matches!(
            of(member(world.company_id, &["time_punch:read"])).await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(matches!(
            of(world.jose_actor()).await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(matches!(
            of(integration(world.company_id, &["time_punch:update"])).await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn an_employee_of_another_company_is_not_found() {
        let world = World::new();

        assert!(matches!(
            set(
                &world,
                &owner(Uuid::now_v7()),
                &world.jose,
                "2026-10-01",
                &FULL_WEEK
            )
            .await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }
}
