use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{PunchLabels, closed_months_untouched, punch_json};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::usecases::{closed_months_of, subjects};
use crate::enterprise::entities::time_punch::TimePunch;

pub struct CheckRoleRequest {
    pub id: Uuid,
    pub accept: bool,
    pub reason: Option<String>,
    pub version: Option<i64>,
}

pub struct CheckRoleResponse {
    pub data: TimePunch,
    pub labels: PunchLabels,
}

pub struct CheckRoleUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl CheckRoleUseCase {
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
        request: CheckRoleRequest,
    ) -> Result<CheckRoleResponse, UseCaseError> {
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
        punch.check_role(request.accept, request.reason.as_deref(), user_id, now)?;
        let months = if request.accept {
            closed_months_of(
                self.time_sheet_closing_repository.as_ref(),
                actor.company_id(),
                &[employee.id()],
            )
            .await?
            .remove(&employee.id())
            .unwrap_or_default()
            .months()
        } else {
            closed_months_untouched(
                self.time_punch_repository.as_ref(),
                self.time_sheet_closing_repository.as_ref(),
                &employee,
                Some(&before),
                &punch,
                now,
            )
            .await?
        };

        let reason = punch
            .choice()
            .and_then(|choice| choice.check.as_ref())
            .and_then(|check| check.reason.as_deref());
        let action = ActionPerformed::new(
            actor,
            "staff.time_punch.check_role",
            "time_punch",
            punch.id(),
        )
        .before(punch_json(&before, None))
        .after(punch_json(&punch, reason))
        .personal_fields(["/reason"])
        .read_permission("time_punch:read")
        .subject_ids(subjects(&employee));
        self.time_punch_repository
            .save(&punch, None, &months, &action)
            .await?;
        punch.mark_saved();

        let labels = PunchLabels::load(
            self.time_punch_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[punch.id()],
        )
        .await?
        .of_the_change(actor, None);
        Ok(CheckRoleResponse {
            data: punch,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Duration};

    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, date, invalid_field, member, owner, rule_code,
    };
    use crate::enterprise::value_objects::pairing::{PunchRole, pairs};

    fn usecase(world: &World) -> CheckRoleUseCase {
        CheckRoleUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
    }

    fn request(id: Uuid, accept: bool, reason: Option<&str>) -> CheckRoleRequest {
        CheckRoleRequest {
            id,
            accept,
            reason: reason.map(str::to_string),
            version: None,
        }
    }

    /// An Entrada, and five hours later a punch he said was another Entrada.
    fn picked(world: &World, entrada: DateTime<Utc>) -> TimePunch {
        world.punch(&world.jose, entrada);
        world.punch_choosing(
            &world.jose,
            entrada + Duration::hours(5),
            PunchRole::Entrada,
        )
    }

    fn minutes(world: &World) -> i64 {
        pairs(&world.store.punches(), Utc::now())
            .iter()
            .map(|pair| pair.minutes())
            .sum()
    }

    #[tokio::test]
    async fn accepting_keeps_the_pairs_and_going_back_to_the_system_pairs_by_the_order() {
        for (accept, reason, counted) in [(true, None, 0), (false, Some("Era a saída"), 300)] {
            let world = World::new();
            let punch = picked(&world, Utc::now() - Duration::hours(8));

            let response = usecase(&world)
                .handle(
                    &world.manager(&["time_punch:update"]),
                    request(punch.id(), accept, reason),
                )
                .await
                .unwrap();

            assert_eq!(minutes(&world), counted);
            assert_eq!(response.data, world.store.punch(punch.id()).unwrap());
            assert!(!response.data.role_to_check());
            let action = world.store.actions()[0].clone();
            assert_eq!(action.action, "staff.time_punch.check_role");
            assert_eq!(action.personal_fields, ["/reason"]);
            assert_eq!(action.read_permission.as_deref(), Some("time_punch:read"));
            assert_eq!(action.after.unwrap()["role_accepted"], accept);
        }
    }

    #[tokio::test]
    async fn refuses_without_a_reason_twice_or_another_version() {
        let world = World::new();
        let punch = picked(&world, Utc::now() - Duration::hours(8));
        let usecase = usecase(&world);
        let owner = owner(world.company_id);

        let blank = usecase
            .handle(&owner, request(punch.id(), false, Some(" ")))
            .await;
        let stale = usecase
            .handle(
                &owner,
                CheckRoleRequest {
                    version: Some(7),
                    ..request(punch.id(), true, None)
                },
            )
            .await;
        usecase
            .handle(&owner, request(punch.id(), true, None))
            .await
            .unwrap();
        let again = usecase
            .handle(&owner, request(punch.id(), true, None))
            .await;

        assert_eq!(invalid_field(blank), "reason");
        assert!(stale.is_err());
        assert_eq!(rule_code(again), "role_not_to_check");
    }

    #[tokio::test]
    async fn a_closed_month_accepts_the_choice_and_never_changes_its_hours() {
        let world = World::new();
        let punch = picked(&world, at(date("2025-10-16"), "07:00"));
        world.close_month(&world.jose, "2025-10");

        let hours = minutes(&world);
        let owner = owner(world.company_id);

        let back = usecase(&world)
            .handle(&owner, request(punch.id(), false, Some("Era a saída")))
            .await;
        assert_eq!(rule_code(back), "month_closed");
        assert!(world.store.punch(punch.id()).unwrap().role_to_check());

        usecase(&world)
            .handle(&owner, request(punch.id(), true, None))
            .await
            .unwrap();
        assert!(!world.store.punch(punch.id()).unwrap().role_to_check());
        assert_eq!(minutes(&world), hours);
    }

    #[tokio::test]
    async fn requires_time_punch_update_in_the_punchs_company() {
        let world = World::new();
        let punch = picked(&world, Utc::now() - Duration::hours(8));

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["time_punch:read"]),
                    request(punch.id(), true, None)
                )
                .await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), request(punch.id(), true, None))
                .await,
            Err(UseCaseError::NotFound("time_punch"))
        ));
    }
}
