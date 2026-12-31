use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, key_reused, once, record_removed};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PunchLabels, closed_months_untouched, punch_json};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::usecases::subjects;
use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::entities::time_punch_adjustment::{Adjustment, TimePunchAdjustment};
use crate::enterprise::value_objects::punch_origin::PunchOrigin;

pub struct AddPunchRequest {
    pub employee_id: Uuid,
    pub punched_at: Option<DateTime<Utc>>,
    pub reason: Option<String>,
    pub retry: Option<RequestKey>,
}

pub struct AddPunchResponse {
    pub data: TimePunch,
    pub labels: PunchLabels,
    /// The punch an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct AddPunchUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl AddPunchUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        time_punch_repository: Arc<dyn TimePunchRepository>,
        time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            employee_repository,
            time_punch_repository,
            time_sheet_closing_repository,
            membership_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AddPunchRequest,
    ) -> Result<AddPunchResponse, UseCaseError> {
        actor.require("time_punch:update")?;
        let user_id = actor.caller().require_user()?;
        let attempt = request
            .retry
            .clone()
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.time_punch_repository.find_attempt(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        let (punch, replayed) = match outcome {
            Outcome::Saved(punch) => (punch, false),
            Outcome::Replayed(id) => {
                let punch = self
                    .time_punch_repository
                    .find_by_id(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                if punch.version() > 1 && !actor.has("time_punch:read") {
                    return Err(key_reused());
                }
                (punch, true)
            }
        };

        let labels = PunchLabels::load(
            self.time_punch_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[punch.id()],
        )
        .await?;
        Ok(AddPunchResponse {
            data: punch,
            labels,
            replayed,
        })
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &AddPunchRequest,
        attempt: Option<&Attempt>,
    ) -> Result<TimePunch, UseCaseError> {
        let now = Utc::now();
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let punch = TimePunch::new(&employee, PunchOrigin::Manager, request.punched_at, now)?;
        let adjustment =
            TimePunchAdjustment::new(&punch, Adjustment::Add, request.reason.as_deref(), user_id)?;
        let months = closed_months_untouched(
            self.time_punch_repository.as_ref(),
            self.time_sheet_closing_repository.as_ref(),
            &employee,
            None,
            &punch,
            now,
        )
        .await?;

        let action =
            ActionPerformed::new(actor, "staff.time_punch.register", "time_punch", punch.id())
                .after(punch_json(&punch, Some(adjustment.reason())))
                .personal_fields(["/reason"])
                .read_permission("time_punch:read")
                .subject_ids(subjects(&employee));
        match attempt {
            Some(attempt) => {
                self.time_punch_repository
                    .register_attempt(
                        &punch,
                        Some(&adjustment),
                        Some(&months),
                        None,
                        &action,
                        attempt,
                    )
                    .await?
            }
            None => {
                self.time_punch_repository
                    .register(&punch, Some(&adjustment), Some(&months), None, &action)
                    .await?
            }
        }
        Ok(punch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, date, days_ago, integration, invalid_field, member, owner, rule_code,
    };
    use crate::enterprise::entities::time_sheet_closing::{NewClosing, TimeSheetClosing};
    use crate::enterprise::value_objects::adjustment_kind::AdjustmentKind;
    use crate::enterprise::value_objects::month::Month;

    fn usecase(world: &World) -> AddPunchUseCase {
        AddPunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
    }

    fn request(world: &World, punched_at: DateTime<Utc>) -> AddPunchRequest {
        AddPunchRequest {
            retry: None,
            employee_id: world.jose.id(),
            punched_at: Some(punched_at),
            reason: Some("Esqueceu de bater a saída".to_string()),
        }
    }

    fn close(world: &World, month: &str) {
        let month = Month::parse(month).unwrap();
        world.store.add_closing(
            TimeSheetClosing::new(
                NewClosing {
                    company_id: world.company_id,
                    employee_id: world.jose.id(),
                    month,
                    signed_on: Some(month.next().first_day()),
                    closed_by: world.manager_user,
                },
                month.next().first_day(),
            )
            .unwrap(),
        );
    }

    #[tokio::test]
    async fn a_manager_adds_a_forgotten_punch_with_a_reason() {
        let world = World::new();
        let day = days_ago(2);
        world.punches(&world.jose, day, &["07:58", "11:30", "13:00"]);

        let response = usecase(&world)
            .handle(
                &world.manager(&["time_punch:update"]),
                request(&world, at(day, "17:30")),
            )
            .await
            .unwrap();

        assert_eq!(response.data.origin(), PunchOrigin::Manager);
        assert_eq!(response.data.punched_at(), at(day, "17:30"));
        assert!(response.labels.adjusted(response.data.id()));
        let adjustment = &response.labels.adjustments_of(response.data.id())[0];
        assert_eq!(adjustment.kind(), AdjustmentKind::Add);
        assert_eq!(adjustment.reason(), "Esqueceu de bater a saída");
        assert_eq!(
            response.labels.user_name(adjustment.adjusted_by()),
            Some("Ana Gestora")
        );
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.time_punch.register");
        assert_eq!(action.personal_fields, ["/reason"]);
        assert_eq!(action.read_permission.as_deref(), Some("time_punch:read"));
    }

    #[tokio::test]
    async fn a_time_in_the_future_or_outside_the_employment_is_invalid() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        for punched_at in [
            Utc::now() + chrono::Duration::minutes(5),
            at(date("2024-02-29"), "08:00"),
        ] {
            assert_eq!(
                invalid_field(usecase.handle(&actor, request(&world, punched_at)).await),
                "punched_at"
            );
        }
    }

    #[tokio::test]
    async fn a_saida_after_the_termination_waits_for_the_termination_to_move() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-11-30")), None).unwrap()
        });
        world.punch(&world.jose, at(date("2025-11-30"), "22:00"));
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let refused = usecase
            .handle(&actor, request(&world, at(date("2025-12-01"), "06:00")))
            .await;
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-12-01")), None).unwrap()
        });
        let added = usecase
            .handle(&actor, request(&world, at(date("2025-12-01"), "06:00")))
            .await;

        assert_eq!(invalid_field(refused), "punched_at");
        assert!(added.is_ok());
    }

    #[tokio::test]
    async fn a_reason_under_three_characters_is_invalid() {
        let world = World::new();

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        AddPunchRequest {
                            reason: Some("ok".to_string()),
                            ..request(&world, at(days_ago(1), "08:00"))
                        }
                    )
                    .await
            ),
            "reason"
        );
    }

    #[tokio::test]
    async fn a_punch_in_a_closed_month_is_refused() {
        let world = World::new();
        close(&world, "2025-10");

        assert_eq!(
            rule_code(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        request(&world, at(date("2025-10-16"), "17:30"))
                    )
                    .await
            ),
            "month_closed"
        );
        assert!(world.store.punches().is_empty());
    }

    #[tokio::test]
    async fn a_saida_early_in_the_next_month_of_a_pair_begun_in_a_closed_one_is_refused() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-10-31"), "22:00"));
        close(&world, "2025-10");

        let refused = usecase(&world)
            .handle(
                &owner(world.company_id),
                request(&world, at(date("2025-11-01"), "06:00")),
            )
            .await;
        let later = usecase(&world)
            .handle(
                &owner(world.company_id),
                request(&world, at(date("2025-11-03"), "07:00")),
            )
            .await;

        assert_eq!(rule_code(refused), "month_closed");
        assert!(later.is_ok());
    }

    #[tokio::test]
    async fn an_employee_or_a_key_cannot_add_punches() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.jose_actor(),
                    request(&world, at(days_ago(1), "08:00"))
                )
                .await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(world.company_id, &["time_punch:update"]),
                    request(&world, at(days_ago(1), "08:00"))
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn an_employee_of_another_company_is_not_found() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    request(&world, at(days_ago(1), "08:00"))
                )
                .await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }

    #[tokio::test]
    async fn the_audit_has_no_before_and_keeps_the_time_the_reason_and_the_people() {
        let world = World::new();
        let day = days_ago(2);

        usecase(&world)
            .handle(
                &world.manager(&["time_punch:update"]),
                request(&world, at(day, "17:30")),
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "time_punch");
        assert!(action.before.is_none());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["employee_id"], serde_json::json!(world.jose.id()));
        assert_eq!(after["punched_at"], serde_json::json!(at(day, "17:30")));
        assert_eq!(after["origin"], "manager");
        assert_eq!(after["reason"], "Esqueceu de bater a saída");
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
        assert!(action.subject_ids.contains(&world.jose_user));
    }

    #[tokio::test]
    async fn the_typed_time_is_cut_to_the_minute() {
        let world = World::new();
        let typed = at(days_ago(2), "17:30") + chrono::Duration::seconds(45);

        let response = usecase(&world)
            .handle(&owner(world.company_id), request(&world, typed))
            .await
            .unwrap();

        assert_eq!(response.data.punched_at(), at(days_ago(2), "17:30"));
    }

    #[tokio::test]
    async fn a_missing_time_is_invalid_on_punched_at() {
        let world = World::new();

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                AddPunchRequest {
                    punched_at: None,
                    ..request(&world, at(days_ago(2), "17:30"))
                },
            )
            .await;

        assert_eq!(invalid_field(result), "punched_at");
    }

    #[tokio::test]
    async fn the_first_and_the_last_day_of_the_employment_take_punches() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.change_admission(days_ago(10));
            jose.change_termination(Some(days_ago(5)));
        });
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let first = usecase
            .handle(&actor, request(&world, at(days_ago(10), "00:00")))
            .await;
        let last = usecase
            .handle(&actor, request(&world, at(days_ago(5), "23:59")))
            .await;
        let before = usecase
            .handle(&actor, request(&world, at(days_ago(11), "23:59")))
            .await;
        let after = usecase
            .handle(&actor, request(&world, at(days_ago(4), "00:00")))
            .await;

        assert!(first.is_ok());
        assert!(last.is_ok());
        assert_eq!(invalid_field(before), "punched_at");
        assert_eq!(invalid_field(after), "punched_at");
    }

    #[tokio::test]
    async fn a_removed_employee_is_not_found() {
        let world = World::new();
        world
            .store
            .update_employee(world.maria.id(), |maria| maria.remove());

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                AddPunchRequest {
                    employee_id: world.maria.id(),
                    ..request(&world, at(days_ago(1), "08:00"))
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("employee"))));
    }

    #[tokio::test]
    async fn a_member_with_only_the_read_permission_cannot_add() {
        let world = World::new();

        let result = usecase(&world)
            .handle(
                &member(world.company_id, &["time_punch:read", "employee:update"]),
                request(&world, at(days_ago(1), "08:00")),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(world.store.punches().is_empty());
    }

    #[tokio::test]
    async fn an_added_punch_in_a_month_after_a_closed_one_is_accepted_and_audited_once() {
        let world = World::new();
        close(&world, "2025-10");

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                request(&world, at(date("2025-11-10"), "08:00")),
            )
            .await;

        assert!(response.is_ok());
        assert_eq!(world.store.actions().len(), 1);
        assert_eq!(world.store.adjustments().len(), 1);
    }

    #[tokio::test]
    async fn a_punch_added_after_the_held_one_pairs_with_it_and_the_closed_month_is_untouched() {
        let world = World::new();
        let (_, held) = world.held_punch();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                request(&world, at(date("2025-11-01"), "09:00")),
            )
            .await
            .unwrap();

        let november = crate::application::usecases::fixtures::sheet_of(&world, "2025-11").await;
        let first = november
            .sheet
            .days()
            .iter()
            .find(|day| day.date() == date("2025-11-01"))
            .unwrap();
        assert_eq!(first.pairs().len(), 1);
        assert_eq!(first.pairs()[0].entrada().punch_id, held.id());
        assert_eq!(
            first.pairs()[0].saida().map(|saida| saida.punch_id),
            Some(response.data.id())
        );
        let october = crate::application::usecases::fixtures::sheet_of(&world, "2025-10").await;
        assert_eq!(october.sheet.total_minutes(), 0);
    }

    #[tokio::test]
    async fn a_saida_added_up_to_the_held_punchs_time_for_the_closed_months_entrada_is_refused() {
        let world = World::new();
        world.held_punch();

        for time in ["01:30", "05:00", "05:59", "06:00"] {
            let result = usecase(&world)
                .handle(
                    &owner(world.company_id),
                    request(&world, at(date("2025-11-01"), time)),
                )
                .await;

            assert_eq!(rule_code(result), "month_closed", "{time}");
        }
        assert_eq!(world.store.punches().len(), 2);
    }
}
