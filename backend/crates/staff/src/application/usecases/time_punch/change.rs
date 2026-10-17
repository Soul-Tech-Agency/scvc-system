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
        World, at, days_ago, invalid_field, owner, rule_code,
    };
    use crate::enterprise::value_objects::adjustment_kind::AdjustmentKind;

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
}
