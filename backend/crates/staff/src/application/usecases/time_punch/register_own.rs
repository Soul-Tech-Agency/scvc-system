use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, key_reused, once, record_removed};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::punch_json;
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::{
    PUNCHES_CHANGED, TimePunchRepository,
};
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::usecases::{closed_months_of, own_employee, subjects};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::time_punch::{TimePunch, not_an_employee};
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::pairing::{ClosedMonths, PunchRole, pair_punches, role_of};
use crate::enterprise::value_objects::punch_origin::PunchOrigin;

pub const PUNCHES_CHANGED_MESSAGE: &str =
    "Seus pontos mudaram. Confira a lista antes de registrar de novo.";

#[derive(Default)]
pub struct RegisterOwnPunchRequest {
    pub last_punch_id: Option<Option<Uuid>>,
    /// The role the employee picked; the same as the suggestion, it isn't kept as a choice.
    pub role: Option<PunchRole>,
    pub retry: Option<RequestKey>,
}

fn punches_changed(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(what) if what == PUNCHES_CHANGED => UseCaseError::Conflict {
            code: "punches_changed",
            message: PUNCHES_CHANGED_MESSAGE.to_string(),
        },
        other => other.into(),
    }
}

pub struct RegisterOwnPunchResponse {
    pub data: TimePunch,
    pub role: PunchRole,
    /// The punch an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterOwnPunchUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
    clock: Arc<dyn Clock>,
}

impl RegisterOwnPunchUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        time_punch_repository: Arc<dyn TimePunchRepository>,
        time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            employee_repository,
            time_punch_repository,
            time_sheet_closing_repository,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterOwnPunchRequest,
    ) -> Result<RegisterOwnPunchResponse, UseCaseError> {
        let today = date_of(self.clock.now());
        let employee = own_employee(actor, self.employee_repository.as_ref(), today)
            .await?
            .ok_or_else(not_an_employee)?;
        let closed = closed_months_of(
            self.time_sheet_closing_repository.as_ref(),
            actor.company_id(),
            &[employee.id()],
        )
        .await?
        .remove(&employee.id())
        .unwrap_or_default();
        let attempt = request
            .retry
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.time_punch_repository.find_attempt(attempt),
            self.save(
                actor,
                &employee,
                &closed,
                request.last_punch_id,
                request.role,
                attempt.as_ref(),
            ),
        )
        .await?;
        let (punch, replayed) = match outcome {
            Outcome::Saved(punch) => (punch, false),
            Outcome::Replayed(id) => (self.replayed(&employee, id).await?, true),
        };

        let around = self
            .time_punch_repository
            .for_pairing(
                actor.company_id(),
                &[employee.id()],
                punch.punched_at(),
                None,
            )
            .await?;
        let role = role_of(
            &pair_punches(&around, &closed, self.clock.now()),
            punch.id(),
        )
        .unwrap_or(PunchRole::Entrada);
        Ok(RegisterOwnPunchResponse {
            data: punch,
            role,
            replayed,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        employee: &Employee,
        closed: &ClosedMonths,
        last_punch: Option<Option<Uuid>>,
        role: Option<PunchRole>,
        attempt: Option<&Attempt>,
    ) -> Result<TimePunch, UseCaseError> {
        let now = self.clock.now();
        let mut punch = TimePunch::new(employee, PunchOrigin::Employee, None, now)?;
        if let Some(role) = role {
            let mut around = self
                .time_punch_repository
                .for_pairing(
                    actor.company_id(),
                    &[employee.id()],
                    punch.punched_at(),
                    None,
                )
                .await?;
            around.push(punch.clone());
            if role_of(&pair_punches(&around, closed, now), punch.id()) != Some(role) {
                punch.choose_role(role);
            }
        }
        let action =
            ActionPerformed::new(actor, "staff.time_punch.register", "time_punch", punch.id())
                .after(punch_json(&punch, None))
                .subject_ids(subjects(employee));
        let months = closed.months();
        match attempt {
            Some(attempt) => {
                self.time_punch_repository
                    .register_attempt(&punch, None, Some(&months), last_punch, &action, attempt)
                    .await
            }
            None => {
                self.time_punch_repository
                    .register(&punch, None, Some(&months), last_punch, &action)
                    .await
            }
        }
        .map_err(punches_changed)?;
        Ok(punch)
    }

    /// The punch a key saved, while it still counts and is this employee's: the account may have
    /// been linked to another one since.
    async fn replayed(&self, employee: &Employee, id: Uuid) -> Result<TimePunch, UseCaseError> {
        let punch = self
            .time_punch_repository
            .find_by_id(employee.company_id(), id)
            .await?
            .ok_or_else(record_removed)?;
        if punch.employee_id() != employee.id() {
            return Err(key_reused());
        }
        if punch.disregarded() {
            return Err(record_removed());
        }
        Ok(punch)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Duration, Utc};

    use super::*;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::usecases::fixtures::{
        World, at, date, integration, member, owner, rule_code, user,
    };
    use crate::application::usecases::time_punch::add::{AddPunchRequest, AddPunchUseCase};
    use crate::application::usecases::time_sheet::TimeSheetView;
    use crate::application::usecases::time_sheet::get::{GetTimeSheetRequest, GetTimeSheetUseCase};
    use crate::application::usecases::time_sheet::reopen::{
        ReopenTimeSheetRequest, ReopenTimeSheetUseCase,
    };
    use crate::enterprise::value_objects::pairing::PunchRole;
    use crate::enterprise::value_objects::time_sheet::SheetDay;

    async fn sheet(world: &World, month: &str) -> TimeSheetView {
        GetTimeSheetUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
                GetTimeSheetRequest {
                    employee_id: world.jose.id(),
                    month: month.to_string(),
                },
            )
            .await
            .unwrap()
            .data
    }

    fn line<'a>(view: &'a TimeSheetView, day: &str) -> &'a SheetDay {
        view.sheet
            .days()
            .iter()
            .find(|line| line.date() == date(day))
            .unwrap()
    }

    #[tokio::test]
    async fn a_punch_after_its_entradas_month_closed_starts_a_new_pair_until_the_month_reopens() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-10-31"), "22:00"));
        world.close_month_at(&world.jose, "2025-10", at(date("2025-11-01"), "01:00"));

        let own = at_time(&world, at(date("2025-11-01"), "06:00"))
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();
        let october = sheet(&world, "2025-10").await;
        let november = sheet(&world, "2025-11").await;
        let added = AddPunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &owner(world.company_id),
            AddPunchRequest {
                retry: None,
                employee_id: world.jose.id(),
                punched_at: Some(at(date("2025-11-01"), "06:00")),
                reason: Some("Esqueceu de bater a saída".to_string()),
            },
        )
        .await;
        ReopenTimeSheetUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &owner(world.company_id),
            ReopenTimeSheetRequest {
                employee_id: world.jose.id(),
                month: "2025-10".to_string(),
                reason: Some("Conferir a saída".to_string()),
            },
        )
        .await
        .unwrap();
        let reopened = sheet(&world, "2025-10").await;

        assert_eq!(own.role, PunchRole::Entrada);
        let night = &line(&october, "2025-10-31").pairs()[0];
        assert_eq!(night.saida(), None);
        assert!(night.incomplete());
        assert_eq!(october.sheet.total_minutes(), 0);
        let first = &line(&november, "2025-11-01").pairs()[0];
        assert_eq!(first.entrada().punch_id, own.data.id());
        assert_eq!(rule_code(added), "month_closed");
        assert_eq!(world.store.punches().len(), 2);
        let night = &line(&reopened, "2025-10-31").pairs()[0];
        assert_eq!(
            night.saida().map(|saida| saida.punch_id),
            Some(own.data.id())
        );
        assert_eq!(night.minutes(), 8 * 60);
    }

    #[tokio::test]
    async fn a_punch_recorded_before_the_months_closing_closes_its_entrada_as_usual() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-10-31"), "22:00"));
        world.close_month_at(&world.jose, "2025-10", at(date("2025-11-01"), "07:00"));

        let own = at_time(&world, at(date("2025-11-01"), "06:00"))
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();

        assert_eq!(own.role, PunchRole::Saida);
    }

    #[tokio::test]
    async fn the_punch_takes_its_time_after_reading_the_closings_so_a_closing_seen_is_first() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-10-31"), "22:00"));
        let opened = at(date("2025-11-01"), "06:00");
        world.close_month_at(&world.jose, "2025-10", opened + Duration::milliseconds(500));
        let usecase = RegisterOwnPunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(crate::application::ports::fakes::clock::SteppingClock::new(
                &[opened, opened + Duration::seconds(1)],
            )),
        );

        let own = usecase
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();

        assert_eq!(own.data.created_at(), opened + Duration::seconds(1));
        assert_eq!(own.role, PunchRole::Entrada);
    }

    #[tokio::test]
    async fn after_the_termination_the_morning_saida_is_not_his_to_punch() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-11-30")), None).unwrap()
        });
        world.punch(&world.jose, at(date("2025-11-30"), "22:00"));

        let result = at_time(&world, at(date("2025-12-01"), "06:00"))
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await;

        assert_eq!(rule_code(result), "not_an_employee");
    }

    fn usecase(world: &World) -> RegisterOwnPunchUseCase {
        at_time(world, Utc::now())
    }

    fn at_time(world: &World, now: DateTime<Utc>) -> RegisterOwnPunchUseCase {
        RegisterOwnPunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(FixedClock(now)),
        )
    }

    #[tokio::test]
    async fn the_employee_punches_at_the_servers_time_and_learns_its_role() {
        let world = World::new();
        let usecase = usecase(&world);
        let before = Utc::now() - Duration::seconds(1);

        let first = usecase
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();
        let second = usecase
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();

        assert!(first.data.punched_at() >= before && first.data.punched_at() <= Utc::now());
        assert_eq!(first.data.origin(), PunchOrigin::Employee);
        assert_eq!(first.data.employee_id(), world.jose.id());
        assert_eq!(first.role, PunchRole::Entrada);
        assert_eq!(second.role, PunchRole::Saida);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.time_punch.register");
        assert!(action.subject_ids.contains(&world.jose_user));
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
    }

    #[tokio::test]
    async fn a_diarista_with_an_account_punches_too() {
        let world = World::new();

        let response = usecase(&world)
            .handle(&world.antonio_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();

        assert_eq!(response.data.employee_id(), world.antonio.id());
    }

    #[tokio::test]
    async fn anyone_who_is_not_a_current_employee_is_refused() {
        let world = World::new();
        let usecase = usecase(&world);

        for actor in [
            member(world.company_id, &["time_punch:update"]),
            owner(world.company_id),
            integration(world.company_id, crate::PERMISSIONS),
            user(Uuid::now_v7(), world.jose_user, &[]),
        ] {
            assert_eq!(
                rule_code(
                    usecase
                        .handle(&actor, RegisterOwnPunchRequest::default())
                        .await
                ),
                "not_an_employee"
            );
        }
        assert!(world.store.punches().is_empty());
    }

    #[tokio::test]
    async fn before_the_admission_or_after_the_termination_he_is_not_an_employee() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-01-31")), None).unwrap()
        });
        world.store.update_employee(world.antonio.id(), |antonio| {
            antonio.change_admission(date("2999-01-01"))
        });

        for actor in [world.jose_actor(), world.antonio_actor()] {
            assert_eq!(
                rule_code(
                    usecase(&world)
                        .handle(&actor, RegisterOwnPunchRequest::default())
                        .await
                ),
                "not_an_employee"
            );
        }
    }

    #[tokio::test]
    async fn a_punch_after_an_entrada_open_for_more_than_a_day_is_a_new_entrada() {
        let world = World::new();
        world.punch(&world.jose, Utc::now() - Duration::hours(25));

        let response = usecase(&world)
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();

        assert_eq!(response.role, PunchRole::Entrada);
    }

    #[tokio::test]
    async fn a_punch_within_a_day_of_an_entrada_closes_it() {
        let world = World::new();
        world.punch(&world.jose, Utc::now() - Duration::hours(23));

        let response = usecase(&world)
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();

        assert_eq!(response.role, PunchRole::Saida);
    }

    #[tokio::test]
    async fn a_role_against_the_suggestion_is_kept_to_check_and_the_same_one_is_not() {
        for (picked, to_check) in [(PunchRole::Entrada, true), (PunchRole::Saida, false)] {
            let world = World::new();
            world.punch(&world.jose, Utc::now() - Duration::hours(5));

            let response = usecase(&world)
                .handle(
                    &world.jose_actor(),
                    RegisterOwnPunchRequest {
                        role: Some(picked),
                        ..RegisterOwnPunchRequest::default()
                    },
                )
                .await
                .unwrap();

            assert_eq!(response.role, picked);
            let stored = world.store.punch(response.data.id()).unwrap();
            assert_eq!(stored.role_to_check(), to_check);
            let after = world.store.actions()[0].after.clone().unwrap();
            assert_eq!(after.get("chosen_role").is_some(), to_check);
        }
    }

    #[tokio::test]
    async fn the_role_follows_the_order_not_the_day() {
        let world = World::new();
        let now = Utc::now();
        world.punch(&world.jose, now - Duration::hours(20));
        world.punch(&world.jose, now - Duration::hours(10));
        let usecase = usecase(&world);

        let third = usecase
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();
        let fourth = usecase
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();

        assert_eq!(third.role, PunchRole::Entrada);
        assert_eq!(fourth.role, PunchRole::Saida);
    }

    #[tokio::test]
    async fn the_audit_has_the_punch_after_and_no_reason() {
        let world = World::new();

        let response = usecase(&world)
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "time_punch");
        assert_eq!(action.entity_id, response.data.id());
        assert!(action.before.is_none());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["origin"], "employee");
        assert_eq!(after["disregarded"], false);
        assert!(after.get("reason").is_none());
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_removed_employee_cannot_punch() {
        let world = World::new();
        world
            .store
            .update_employee(world.jose.id(), |jose| jose.remove());

        let result = usecase(&world)
            .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
            .await;

        assert_eq!(rule_code(result), "not_an_employee");
    }
}
