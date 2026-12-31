use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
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

pub struct DisregardPunchRequest {
    pub id: Uuid,
    pub reason: Option<String>,
}

pub struct DisregardPunchResponse {
    pub data: TimePunch,
    pub labels: PunchLabels,
}

pub struct DisregardPunchUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl DisregardPunchUseCase {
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
        request: DisregardPunchRequest,
    ) -> Result<DisregardPunchResponse, UseCaseError> {
        actor.require("time_punch:update")?;
        let user_id = actor.caller().require_user()?;

        let now = Utc::now();
        let mut punch = self
            .time_punch_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("time_punch"))?;
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), punch.employee_id())
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let before = punch.clone();
        punch.disregard()?;
        let adjustment = TimePunchAdjustment::new(
            &punch,
            Adjustment::Disregard,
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

        let action = ActionPerformed::new(
            actor,
            "staff.time_punch.disregard",
            "time_punch",
            punch.id(),
        )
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
        Ok(DisregardPunchResponse {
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
    use crate::application::usecases::time_punch::change::{
        ChangePunchRequest, ChangePunchUseCase,
    };
    use crate::enterprise::entities::time_sheet_closing::{NewClosing, TimeSheetClosing};
    use crate::enterprise::value_objects::adjustment_kind::AdjustmentKind;
    use crate::enterprise::value_objects::month::Month;

    fn usecase(world: &World) -> DisregardPunchUseCase {
        DisregardPunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
    }

    fn request(id: Uuid) -> DisregardPunchRequest {
        DisregardPunchRequest {
            id,
            reason: Some("Marcação em duplicidade".to_string()),
        }
    }

    #[tokio::test]
    async fn disregards_a_punch_once_keeping_it_visible() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));
        let usecase = usecase(&world);
        let actor = world.manager(&["time_punch:update"]);

        let response = usecase.handle(&actor, request(punch.id())).await.unwrap();
        let again = usecase.handle(&actor, request(punch.id())).await;

        assert!(response.data.disregarded());
        assert!(!response.labels.adjusted(punch.id()));
        assert_eq!(
            response.labels.adjustments_of(punch.id())[0].kind(),
            AdjustmentKind::Disregard
        );
        assert!(world.store.punch(punch.id()).unwrap().disregarded());
        assert_eq!(rule_code(again), "punch_disregarded");
        assert_eq!(
            world.store.actions()[0].action,
            "staff.time_punch.disregard"
        );
    }

    #[tokio::test]
    async fn an_earlier_reason_is_not_answered_without_time_punch_read() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));
        ChangePunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &owner(world.company_id),
            ChangePunchRequest {
                id: punch.id(),
                punched_at: Some(at(days_ago(2), "07:50")),
                reason: Some("Atestado".to_string()),
                version: None,
            },
        )
        .await
        .unwrap();

        let response = usecase(&world)
            .handle(&world.manager(&["time_punch:update"]), request(punch.id()))
            .await
            .unwrap();

        let adjustments = response.labels.adjustments_of(punch.id());
        assert_eq!(adjustments.len(), 1);
        assert_eq!(adjustments[0].kind(), AdjustmentKind::Disregard);
        assert!(response.labels.adjusted(punch.id()));
    }

    #[tokio::test]
    async fn requires_a_reason() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        DisregardPunchRequest {
                            id: punch.id(),
                            reason: Some(" ".to_string()),
                        }
                    )
                    .await
            ),
            "reason"
        );
    }

    #[tokio::test]
    async fn a_punch_of_a_closed_month_is_not_disregarded() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(date("2025-10-16"), "07:58"));
        let month = Month::parse("2025-10").unwrap();
        world.store.add_closing(
            TimeSheetClosing::new(
                NewClosing {
                    company_id: world.company_id,
                    employee_id: world.jose.id(),
                    month,
                    signed_on: Some(date("2025-11-03")),
                    closed_by: world.manager_user,
                },
                date("2025-11-03"),
            )
            .unwrap(),
        );

        assert_eq!(
            rule_code(
                usecase(&world)
                    .handle(&owner(world.company_id), request(punch.id()))
                    .await
            ),
            "month_closed"
        );
    }

    #[tokio::test]
    async fn requires_time_punch_update() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["time_punch:read"]),
                    request(punch.id())
                )
                .await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_keeps_the_punch_before_and_after_with_the_reason_as_personal() {
        let world = World::new();
        let day = days_ago(2);
        let punch = world.punch(&world.jose, at(day, "07:58"));

        usecase(&world)
            .handle(&world.manager(&["time_punch:update"]), request(punch.id()))
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "time_punch");
        assert_eq!(action.entity_id, punch.id());
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert_eq!(before["disregarded"], false);
        assert_eq!(after["disregarded"], true);
        assert_eq!(after["reason"], "Marcação em duplicidade");
        assert_eq!(before["punched_at"], after["punched_at"]);
        assert_eq!(action.personal_fields, ["/reason"]);
        assert_eq!(action.read_permission.as_deref(), Some("time_punch:read"));
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
        assert!(action.subject_ids.contains(&world.jose_user));
    }

    #[tokio::test]
    async fn a_disregarded_punch_leaves_the_pairs_and_the_next_one_pairs_again() {
        let world = World::new();
        let day = days_ago(2);
        let punches = world.punches(&world.jose, day, &["07:58", "08:00", "11:30"]);

        usecase(&world)
            .handle(&owner(world.company_id), request(punches[1].id()))
            .await
            .unwrap();

        let stored = world.store.punches();
        let pairs = crate::enterprise::value_objects::pairing::pairs(&stored, Utc::now());
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].minutes(), 212);
    }

    #[tokio::test]
    async fn the_saida_of_a_pair_begun_in_a_closed_month_is_not_disregarded() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-10-31"), "22:00"));
        let saida = world.punch(&world.jose, at(date("2025-11-01"), "06:00"));
        world.close_month(&world.jose, "2025-10");

        let result = usecase(&world)
            .handle(&owner(world.company_id), request(saida.id()))
            .await;

        assert_eq!(rule_code(result), "month_closed");
        assert!(!world.store.punch(saida.id()).unwrap().disregarded());
    }

    #[tokio::test]
    async fn disregarding_in_an_open_month_that_shifts_the_pairs_of_a_closed_one_is_refused() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-09-30"), "20:00"));
        let second = world.punch(&world.jose, at(date("2025-09-30"), "21:00"));
        world.punch(&world.jose, at(date("2025-10-01"), "08:00"));
        world.close_month(&world.jose, "2025-10");

        let result = usecase(&world)
            .handle(&owner(world.company_id), request(second.id()))
            .await;

        assert_eq!(rule_code(result), "month_closed");
    }

    #[tokio::test]
    async fn a_punch_of_an_open_month_is_disregarded_beside_a_closed_one() {
        let world = World::new();
        let november = world.punch(&world.jose, at(date("2025-11-10"), "08:00"));
        world.close_month(&world.jose, "2025-10");

        let result = usecase(&world)
            .handle(&owner(world.company_id), request(november.id()))
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn another_companys_punch_is_not_found_and_a_key_is_forbidden() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));

        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), request(punch.id()))
                .await,
            Err(UseCaseError::NotFound("time_punch"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(world.company_id, &["time_punch:update"]),
                    request(punch.id())
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(!world.store.punch(punch.id()).unwrap().disregarded());
    }

    #[tokio::test]
    async fn the_employee_never_disregards_his_own_punch() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));

        assert!(matches!(
            usecase(&world)
                .handle(&world.jose_actor(), request(punch.id()))
                .await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
    }

    #[tokio::test]
    async fn the_held_punch_can_be_disregarded_and_the_closed_month_stays_as_it_was() {
        let world = World::new();
        let (_, held) = world.held_punch();

        let result = usecase(&world)
            .handle(&owner(world.company_id), request(held.id()))
            .await;

        assert!(result.is_ok());
        let october = crate::application::usecases::fixtures::sheet_of(&world, "2025-10").await;
        assert_eq!(october.sheet.total_minutes(), 0);
        let night = october
            .sheet
            .days()
            .iter()
            .find(|day| day.date() == date("2025-10-31"))
            .unwrap();
        assert!(night.incomplete());
    }

    #[tokio::test]
    async fn the_saida_that_closed_the_entrada_before_the_closing_is_not_disregarded() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-10-31"), "22:00"));
        let saida = world.punch(&world.jose, at(date("2025-11-01"), "00:30"));
        world.close_month_at(&world.jose, "2025-10", at(date("2025-11-01"), "01:00"));
        world.punch(&world.jose, at(date("2025-11-01"), "06:00"));

        let result = usecase(&world)
            .handle(&owner(world.company_id), request(saida.id()))
            .await;

        assert_eq!(rule_code(result), "month_closed");
    }
}
