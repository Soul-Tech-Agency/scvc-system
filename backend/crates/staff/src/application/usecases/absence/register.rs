use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{absence_action, absence_json, keep_closed_months};
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::repositories::traits::work_schedule_repository::WorkScheduleRepository;
use crate::application::usecases::rule;
use crate::application::usecases::work_schedule::{only_registered, read_for_change};
use crate::enterprise::entities::absence::{Absence, NewAbsence};
use crate::enterprise::value_objects::absence_kind::AbsenceKind;

pub struct RegisterAbsenceRequest {
    pub employee_id: Uuid,
    pub kind: Option<String>,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
}

pub struct RegisterAbsenceResponse {
    pub data: Absence,
}

pub struct RegisterAbsenceUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    work_schedule_repository: Arc<dyn WorkScheduleRepository>,
    absence_repository: Arc<dyn AbsenceRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
}

impl RegisterAbsenceUseCase {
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
        request: RegisterAbsenceRequest,
    ) -> Result<RegisterAbsenceResponse, UseCaseError> {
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
        let absence = Absence::new(NewAbsence {
            company_id: employee.company_id(),
            employee_id: employee.id(),
            kind: request
                .kind
                .as_deref()
                .map(AbsenceKind::parse)
                .transpose()?,
            starts_on: request.starts_on,
            ends_on: request.ends_on,
        })?;
        keep_closed_months(&absence, &read)?;
        let taken = read
            .absences
            .iter()
            .find_map(|stored| absence.first_day_shared_with(stored));
        if let Some(day) = taken {
            return Err(rule(
                "absence_overlaps",
                &format!(
                    "Já existe uma ausência em {}. Remova a outra antes.",
                    day.format("%d/%m/%Y")
                ),
            ));
        }

        let action = absence_action(actor, "staff.employee.absence_register", &employee)
            .after(absence_json(&absence));
        self.absence_repository
            .register(&absence, user_id, &read, &action)
            .await?;
        Ok(RegisterAbsenceResponse { data: absence })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, date, integration, invalid_field, member, owner, rule_code,
    };
    use crate::enterprise::entities::employee::Employee;

    async fn send(
        world: &World,
        actor: &Actor,
        request: RegisterAbsenceRequest,
    ) -> Result<Absence, UseCaseError> {
        RegisterAbsenceUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
        )
        .handle(actor, request)
        .await
        .map(|response| response.data)
    }

    fn vacation(employee: &Employee, first: &str, last: &str) -> RegisterAbsenceRequest {
        RegisterAbsenceRequest {
            employee_id: employee.id(),
            kind: Some("vacation".to_string()),
            starts_on: Some(date(first)),
            ends_on: Some(date(last)),
        }
    }

    #[tokio::test]
    async fn registers_an_absence_and_audits_only_its_kind_and_days() {
        let world = World::new();

        let absence = send(
            &world,
            &owner(world.company_id),
            vacation(&world.jose, "2026-10-19", "2026-10-30"),
        )
        .await
        .unwrap();

        assert_eq!(absence.kind(), AbsenceKind::Vacation);
        assert_eq!(world.store.absences(), [absence]);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.employee.absence_register");
        assert_eq!(action.entity_id, world.jose.id());
        assert_eq!(action.before, None);
        assert_eq!(
            action.after,
            Some(json!({
                "absence_id": absence.id(), "employee_id": world.jose.id(),
                "kind": "vacation", "starts_on": "2026-10-19", "ends_on": "2026-10-30"
            }))
        );
        assert_eq!(action.personal_fields, ["/kind", "/starts_on", "/ends_on"]);
        assert_eq!(action.read_permission.as_deref(), Some("time_punch:read"));
        assert!(action.subject_ids.contains(&world.jose_user));
        assert!(world.store.events().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_overlap_and_says_the_first_day_taken() {
        let world = World::new();
        let boss = owner(world.company_id);
        world.absence(&world.jose, "day_off", "2026-10-17", "2026-10-17");
        world.absence(&world.jose, "vacation", "2026-10-19", "2026-10-30");

        for (first, last, taken) in [
            ("2026-10-30", "2026-11-03", "30/10/2026"),
            ("2026-10-01", "2026-10-31", "17/10/2026"),
        ] {
            let Err(UseCaseError::Domain(DomainError::Rule { code, message })) =
                send(&world, &boss, vacation(&world.jose, first, last)).await
            else {
                panic!("expected a rule for {first}");
            };
            assert_eq!(code, "absence_overlaps");
            assert_eq!(
                message,
                format!("Já existe uma ausência em {taken}. Remova a outra antes.")
            );
        }
        for accepted in [
            vacation(&world.jose, "2026-10-18", "2026-10-18"),
            vacation(&world.jose, "2026-10-31", "2026-11-03"),
            vacation(&world.maria, "2026-10-19", "2026-10-30"),
        ] {
            assert!(send(&world, &boss, accepted).await.is_ok());
        }
    }

    #[tokio::test]
    async fn rejects_any_day_in_a_closed_month() {
        let world = World::new();
        let boss = owner(world.company_id);
        world.close_month(&world.jose, "2025-09");

        for (first, last) in [
            ("2025-09-10", "2025-09-10"),
            ("2025-08-01", "2025-09-01"),
            ("2025-09-30", "2025-10-05"),
        ] {
            let refused = send(&world, &boss, vacation(&world.jose, first, last)).await;
            assert_eq!(rule_code(refused), "month_closed", "{first}");
        }
        let after = vacation(&world.jose, "2025-10-01", "2025-10-05");
        assert!(send(&world, &boss, after).await.is_ok());
    }

    #[tokio::test]
    async fn rejects_a_day_laborer_and_missing_or_unknown_fields() {
        let world = World::new();
        let boss = owner(world.company_id);
        let days = || vacation(&world.jose, "2026-10-19", "2026-10-30");

        let day_laborer = vacation(&world.antonio, "2026-10-19", "2026-10-30");
        assert_eq!(
            rule_code(send(&world, &boss, day_laborer).await),
            "only_registered"
        );
        for (request, field) in [
            (
                RegisterAbsenceRequest {
                    kind: None,
                    ..days()
                },
                "kind",
            ),
            (
                RegisterAbsenceRequest {
                    kind: Some("sick".to_string()),
                    ..days()
                },
                "kind",
            ),
            (
                RegisterAbsenceRequest {
                    starts_on: None,
                    ..days()
                },
                "starts_on",
            ),
            (
                RegisterAbsenceRequest {
                    ends_on: None,
                    ..days()
                },
                "ends_on",
            ),
            (vacation(&world.jose, "2026-10-30", "2026-10-19"), "ends_on"),
        ] {
            assert_eq!(invalid_field(send(&world, &boss, request).await), field);
        }
        assert!(world.store.absences().is_empty());
    }

    #[tokio::test]
    async fn only_a_person_with_time_punch_update_of_the_company_registers_it() {
        let world = &World::new();
        let of = |actor: Actor| async move {
            let request = vacation(&world.jose, "2026-10-19", "2026-10-30");
            send(world, &actor, request).await
        };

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
        assert!(matches!(
            of(owner(Uuid::now_v7())).await,
            Err(UseCaseError::NotFound("employee"))
        ));
        assert!(world.store.absences().is_empty());
        assert!(of(world.manager(&["time_punch:update"])).await.is_ok());
    }
}
