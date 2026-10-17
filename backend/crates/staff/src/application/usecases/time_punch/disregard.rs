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
        .subject_ids(subjects(&employee));
        self.time_punch_repository
            .save(&punch, &adjustment, &months, &action)
            .await?;
        punch.mark_saved();

        let labels = PunchLabels::load(
            self.time_punch_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[punch.id()],
        )
        .await?;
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
        World, at, date, days_ago, invalid_field, member, owner, rule_code,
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
}
