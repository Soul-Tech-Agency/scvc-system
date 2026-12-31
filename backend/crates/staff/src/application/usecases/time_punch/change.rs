use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{PunchLabels, closed_months_untouched, punch_json};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::usecases::subjects;
use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::entities::time_punch_adjustment::{Adjustment, TimePunchAdjustment};

pub struct ChangePunchRequest {
    pub id: Uuid,
    pub punched_at: Option<DateTime<Utc>>,
    pub reason: Option<String>,
    pub version: Option<i64>,
}

pub struct ChangePunchResponse {
    pub data: TimePunch,
    pub labels: PunchLabels,
}

pub struct ChangePunchUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl ChangePunchUseCase {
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
        request: ChangePunchRequest,
    ) -> Result<ChangePunchResponse, UseCaseError> {
        actor.require("time_punch:update")?;
        let user_id = actor.caller().require_user()?;

        let now = Utc::now();
        let mut punch = self
            .time_punch_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("time_punch"))?;
        if request
            .version
            .is_some_and(|version| version != punch.version())
        {
            return Err(RepositoryError::Conflict("staff.time_punches".to_string()).into());
        }
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), punch.employee_id())
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let before = punch.clone();
        punch.change(&employee, request.punched_at, now)?;
        let adjustment = TimePunchAdjustment::new(
            &punch,
            Adjustment::Change {
                before: before.punched_at(),
            },
            request.reason.as_deref(),
            user_id,
        )?;
        let months = closed_months_untouched(
            self.time_punch_repository.as_ref(),
            self.time_sheet_closing_repository.as_ref(),
            &employee,
            Some(&before),
            &punch,
            now,
        )
        .await?;

        let action =
            ActionPerformed::new(actor, "staff.time_punch.change", "time_punch", punch.id())
                .before(punch_json(&before, None))
                .after(punch_json(&punch, Some(adjustment.reason())))
                .personal_fields(["/reason"])
                .read_permission("time_punch:read")
                .subject_ids(subjects(&employee));
        self.time_punch_repository
            .save(&punch, Some(&adjustment), &months, &action)
            .await?;
        punch.mark_saved();

        let labels = PunchLabels::load(
            self.time_punch_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[punch.id()],
        )
        .await?
        .of_the_change(actor, Some(&adjustment));
        Ok(ChangePunchResponse {
            data: punch,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, date, days_ago, integration, invalid_field, member, owner, rule_code,
    };
    use crate::enterprise::value_objects::adjustment_kind::AdjustmentKind;

    fn change_to(id: Uuid, punched_at: DateTime<Utc>) -> ChangePunchRequest {
        ChangePunchRequest {
            id,
            punched_at: Some(punched_at),
            reason: Some("Ajuste do gestor".to_string()),
            version: None,
        }
    }

    fn usecase(world: &World) -> ChangePunchUseCase {
        ChangePunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
    }

    #[tokio::test]
    async fn the_manager_changes_the_time_and_the_history_keeps_the_original() {
        let world = World::new();
        let day = days_ago(2);
        let punch = world.punch(&world.jose, at(day, "07:58"));

        let response = usecase(&world)
            .handle(
                &world.manager(&["time_punch:update"]),
                ChangePunchRequest {
                    id: punch.id(),
                    punched_at: Some(at(day, "07:50")),
                    reason: Some("Chegou antes, o celular travou".to_string()),
                    version: Some(1),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.punched_at(), at(day, "07:50"));
        assert_eq!(response.data.version(), 2);
        let adjustment = &response.labels.adjustments_of(punch.id())[0];
        assert_eq!(adjustment.kind(), AdjustmentKind::Change);
        assert_eq!(adjustment.before(), Some(at(day, "07:58")));
        assert_eq!(adjustment.after(), Some(at(day, "07:50")));
        assert!(response.labels.adjusted(punch.id()));
        assert_eq!(
            world.store.punch(punch.id()).unwrap().punched_at(),
            at(day, "07:50")
        );
        assert_eq!(world.store.actions()[0].action, "staff.time_punch.change");
    }

    #[tokio::test]
    async fn earlier_reasons_are_answered_only_to_who_reads_the_punches() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));
        let request = |time: &str, reason: &str| ChangePunchRequest {
            id: punch.id(),
            punched_at: Some(at(days_ago(2), time)),
            reason: Some(reason.to_string()),
            version: None,
        };
        let reasons = |response: &ChangePunchResponse| -> Vec<String> {
            response
                .labels
                .adjustments_of(punch.id())
                .iter()
                .map(|adjustment| adjustment.reason().to_string())
                .collect()
        };
        let only_update = world.manager(&["time_punch:update"]);
        let reader = world.manager(&["time_punch:update", "time_punch:read"]);

        usecase(&world)
            .handle(&reader, request("07:50", "Atestado"))
            .await
            .unwrap();
        let hidden = usecase(&world)
            .handle(&only_update, request("07:51", "Relógio adiantado"))
            .await
            .unwrap();
        let read = usecase(&world)
            .handle(&reader, request("07:52", "Conferido"))
            .await
            .unwrap();

        assert_eq!(reasons(&hidden), ["Relógio adiantado"]);
        assert!(hidden.labels.adjusted(punch.id()));
        assert_eq!(reasons(&read).len(), 3);
    }

    #[tokio::test]
    async fn a_disregarded_punch_does_not_change() {
        let world = World::new();
        let day = days_ago(2);
        let punch = world.punch(&world.jose, at(day, "07:58"));
        world
            .store
            .update_punch(punch.id(), |punch| punch.disregard().unwrap());

        assert_eq!(
            rule_code(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        ChangePunchRequest {
                            id: punch.id(),
                            punched_at: Some(at(day, "07:50")),
                            reason: Some("Ajuste".to_string()),
                            version: None,
                        }
                    )
                    .await
            ),
            "punch_disregarded"
        );
    }

    #[tokio::test]
    async fn without_a_reason_or_with_a_future_time_it_is_invalid() {
        let world = World::new();
        let day = days_ago(2);
        let punch = world.punch(&world.jose, at(day, "07:58"));
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        assert_eq!(
            invalid_field(
                usecase
                    .handle(
                        &actor,
                        ChangePunchRequest {
                            id: punch.id(),
                            punched_at: Some(at(day, "07:50")),
                            reason: None,
                            version: None,
                        }
                    )
                    .await
            ),
            "reason"
        );
        assert_eq!(
            invalid_field(
                usecase
                    .handle(
                        &actor,
                        ChangePunchRequest {
                            id: punch.id(),
                            punched_at: Some(Utc::now() + chrono::Duration::hours(1)),
                            reason: Some("Ajuste".to_string()),
                            version: None,
                        }
                    )
                    .await
            ),
            "punched_at"
        );
    }

    #[tokio::test]
    async fn another_version_is_a_conflict_and_another_companys_punch_is_not_found() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));
        let request = |version: Option<i64>| ChangePunchRequest {
            id: punch.id(),
            punched_at: Some(at(days_ago(2), "07:50")),
            reason: Some("Ajuste".to_string()),
            version,
        };

        assert!(matches!(
            usecase(&world)
                .handle(&owner(world.company_id), request(Some(9)))
                .await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), request(None))
                .await,
            Err(UseCaseError::NotFound("time_punch"))
        ));
    }

    #[tokio::test]
    async fn the_employee_never_adjusts_his_own_punch() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.jose_actor(),
                    ChangePunchRequest {
                        id: punch.id(),
                        punched_at: Some(at(days_ago(2), "07:50")),
                        reason: Some("Ajuste".to_string()),
                        version: None,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_keeps_the_time_before_and_after_the_reason_and_the_people() {
        let world = World::new();
        let day = days_ago(2);
        let punch = world.punch(&world.jose, at(day, "07:58"));

        usecase(&world)
            .handle(
                &world.manager(&["time_punch:update"]),
                change_to(punch.id(), at(day, "07:50")),
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "time_punch");
        assert_eq!(action.entity_id, punch.id());
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert_eq!(before["punched_at"], serde_json::json!(at(day, "07:58")));
        assert!(before.get("reason").is_none());
        assert_eq!(after["punched_at"], serde_json::json!(at(day, "07:50")));
        assert_eq!(after["reason"], "Ajuste do gestor");
        assert_eq!(action.personal_fields, ["/reason"]);
        assert_eq!(action.read_permission.as_deref(), Some("time_punch:read"));
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
        assert!(action.subject_ids.contains(&world.jose_user));
    }

    #[tokio::test]
    async fn a_punch_of_a_closed_month_does_not_change() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(date("2025-10-16"), "07:58"));
        world.close_month(&world.jose, "2025-10");

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                change_to(punch.id(), at(date("2025-10-16"), "07:50")),
            )
            .await;

        assert_eq!(rule_code(result), "month_closed");
        assert_eq!(
            world.store.punch(punch.id()).unwrap().punched_at(),
            at(date("2025-10-16"), "07:58")
        );
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_punch_does_not_move_into_a_closed_month_nor_out_of_one() {
        let world = World::new();
        let november = world.punch(&world.jose, at(date("2025-11-10"), "08:00"));
        let october = world.punch(&world.jose, at(date("2025-10-16"), "08:00"));
        world.close_month(&world.jose, "2025-10");
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let into = usecase
            .handle(
                &actor,
                change_to(november.id(), at(date("2025-10-20"), "08:00")),
            )
            .await;
        let out = usecase
            .handle(
                &actor,
                change_to(october.id(), at(date("2025-11-12"), "08:00")),
            )
            .await;

        assert_eq!(rule_code(into), "month_closed");
        assert_eq!(rule_code(out), "month_closed");
    }

    #[tokio::test]
    async fn the_saida_of_a_pair_begun_in_a_closed_month_does_not_change() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-10-31"), "22:00"));
        let saida = world.punch(&world.jose, at(date("2025-11-01"), "06:00"));
        world.close_month(&world.jose, "2025-10");
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let shorter = usecase
            .handle(
                &actor,
                change_to(saida.id(), at(date("2025-11-01"), "05:00")),
            )
            .await;
        let leaving_the_window = usecase
            .handle(
                &actor,
                change_to(saida.id(), at(date("2025-11-03"), "08:00")),
            )
            .await;

        assert_eq!(rule_code(shorter), "month_closed");
        assert_eq!(rule_code(leaving_the_window), "month_closed");
    }

    #[tokio::test]
    async fn a_change_in_an_open_month_leaves_a_closed_one_alone() {
        let world = World::new();
        let september = world.punch(&world.jose, at(date("2025-09-10"), "08:00"));
        let november = world.punch(&world.jose, at(date("2025-11-10"), "08:00"));
        world.close_month(&world.jose, "2025-10");
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let earlier = usecase
            .handle(
                &actor,
                change_to(september.id(), at(date("2025-09-10"), "09:00")),
            )
            .await;
        let later = usecase
            .handle(
                &actor,
                change_to(november.id(), at(date("2025-11-10"), "09:00")),
            )
            .await;

        assert!(earlier.is_ok());
        assert!(later.is_ok());
    }

    #[tokio::test]
    async fn a_key_or_a_member_without_the_permission_cannot_change() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));
        let request = || change_to(punch.id(), at(days_ago(2), "07:50"));

        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(world.company_id, &["time_punch:update"]),
                    request()
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&member(world.company_id, &["time_punch:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
    }

    #[tokio::test]
    async fn a_punch_without_a_time_is_invalid_on_punched_at() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                ChangePunchRequest {
                    punched_at: None,
                    ..change_to(punch.id(), at(days_ago(2), "07:50"))
                },
            )
            .await;

        assert_eq!(invalid_field(result), "punched_at");
    }

    #[tokio::test]
    async fn a_manager_cannot_make_the_held_punch_close_the_entrada_of_a_closed_month() {
        let world = World::new();
        let (_, held) = world.held_punch();

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                change_to(held.id(), at(date("2025-11-01"), "06:10")),
            )
            .await;

        assert_eq!(rule_code(result), "month_closed");
        assert_eq!(
            world.store.punch(held.id()).unwrap().punched_at(),
            at(date("2025-11-01"), "06:00")
        );
        assert!(world.store.actions().is_empty());
        let october = crate::application::usecases::fixtures::sheet_of(&world, "2025-10").await;
        let night = october
            .sheet
            .days()
            .iter()
            .find(|day| day.date() == date("2025-10-31"))
            .unwrap();
        assert!(night.incomplete());
        assert_eq!(october.sheet.total_minutes(), 0);
    }

    #[tokio::test]
    async fn the_held_punch_moves_freely_out_of_the_entradas_window() {
        let world = World::new();
        let (_, held) = world.held_punch();

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                change_to(held.id(), at(date("2025-11-03"), "08:00")),
            )
            .await;

        assert!(result.is_ok());
        let october = crate::application::usecases::fixtures::sheet_of(&world, "2025-10").await;
        assert_eq!(october.sheet.total_minutes(), 0);
    }

    #[tokio::test]
    async fn after_the_month_is_reopened_the_held_punch_changes_as_any_other() {
        use crate::application::usecases::time_sheet::reopen::{
            ReopenTimeSheetRequest, ReopenTimeSheetUseCase,
        };
        let world = World::new();
        let (_, held) = world.held_punch();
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

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                change_to(held.id(), at(date("2025-11-01"), "06:10")),
            )
            .await;

        assert!(result.is_ok());
    }
}
