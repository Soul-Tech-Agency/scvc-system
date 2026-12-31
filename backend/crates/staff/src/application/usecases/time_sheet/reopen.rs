use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{closing_json, closing_names};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::usecases::subjects;
use crate::enterprise::entities::time_sheet_closing::TimeSheetClosing;
use crate::enterprise::value_objects::month::Month;

pub struct ReopenTimeSheetRequest {
    pub employee_id: Uuid,
    pub month: String,
    pub reason: Option<String>,
}

pub struct ReopenTimeSheetResponse {
    pub data: TimeSheetClosing,
    pub names: HashMap<Uuid, String>,
}

pub struct ReopenTimeSheetUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl ReopenTimeSheetUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            employee_repository,
            time_sheet_closing_repository,
            membership_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReopenTimeSheetRequest,
    ) -> Result<ReopenTimeSheetResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        actor.require_owner()?;

        let month = Month::parse(&request.month)?;
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let mut closing = self
            .time_sheet_closing_repository
            .find_open(actor.company_id(), employee.id(), month)
            .await?
            .ok_or(UseCaseError::NotFound("time_sheet_closing"))?;
        let before = closing.clone();
        closing.reopen(user_id, request.reason.as_deref())?;

        let action = ActionPerformed::new(
            actor,
            "staff.time_sheet_closing.reopen",
            "time_sheet_closing",
            closing.id(),
        )
        .before(closing_json(&before))
        .after(closing_json(&closing))
        .personal_fields(["/reopen_reason"])
        .read_permission("time_punch:read")
        .subject_ids(subjects(&employee));
        self.time_sheet_closing_repository
            .save(&closing, &action)
            .await?;

        let names = closing_names(self.membership_directory.as_ref(), Some(&closing)).await?;
        Ok(ReopenTimeSheetResponse {
            data: closing,
            names,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, days_ago, integration, invalid_field, member, owner,
    };
    use crate::application::usecases::time_punch::add::{AddPunchRequest, AddPunchUseCase};
    use crate::application::usecases::time_sheet::close::{
        CloseTimeSheetRequest, CloseTimeSheetUseCase,
    };

    fn last_month() -> Month {
        Month::of(Month::of(days_ago(0)).first_day() - Duration::days(1))
    }

    async fn closed(world: &World) {
        CloseTimeSheetUseCase::new(world.store.clone(), world.sources())
            .handle(
                &owner(world.company_id),
                CloseTimeSheetRequest {
                    employee_id: world.jose.id(),
                    month: last_month().label(),
                    signed_on: Some(days_ago(0)),
                    confirm_long_days: false,
                    confirm_roles_to_check: false,
                    long_nights: Vec::new(),
                },
            )
            .await
            .unwrap();
    }

    fn usecase(world: &World) -> ReopenTimeSheetUseCase {
        ReopenTimeSheetUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
    }

    fn request(world: &World, reason: Option<&str>) -> ReopenTimeSheetRequest {
        ReopenTimeSheetRequest {
            employee_id: world.jose.id(),
            month: last_month().label(),
            reason: reason.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn reopens_with_a_reason_and_audits_it() {
        let world = World::new();
        closed(&world).await;

        let response = usecase(&world)
            .handle(
                &world.owner_with_name(),
                request(&world, Some("Faltou a saída do dia 16")),
            )
            .await
            .unwrap();

        let reopening = response.data.reopening().unwrap();
        assert_eq!(reopening.reason, "Faltou a saída do dia 16");
        assert_eq!(
            response.names.get(&reopening.by).map(String::as_str),
            Some("Ana Gestora")
        );
        let action = &world.store.actions()[1];
        assert_eq!(action.action, "staff.time_sheet_closing.reopen");
        assert_eq!(action.personal_fields, ["/reopen_reason"]);
        assert_eq!(action.read_permission.as_deref(), Some("time_punch:read"));
        assert!(world.store.closings()[0].is_reopened());
    }

    #[tokio::test]
    async fn a_reopened_month_can_be_closed_again() {
        let world = World::new();
        closed(&world).await;
        usecase(&world)
            .handle(&owner(world.company_id), request(&world, Some("Ajuste")))
            .await
            .unwrap();

        closed(&world).await;

        assert_eq!(world.store.closings().len(), 2);
    }

    #[tokio::test]
    async fn requires_a_reason_and_a_closed_month() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(&owner(world.company_id), request(&world, Some("Ajuste")))
                .await,
            Err(UseCaseError::NotFound("time_sheet_closing"))
        ));
        closed(&world).await;
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(&owner(world.company_id), request(&world, None))
                    .await
            ),
            "reason"
        );
    }

    #[tokio::test]
    async fn only_an_owner_reopens() {
        let world = World::new();
        closed(&world).await;

        for actor in [
            world.jose_actor(),
            world.manager(&["time_punch:read", "time_punch:update"]),
        ] {
            assert!(matches!(
                usecase(&world)
                    .handle(&actor, request(&world, Some("Ajuste")))
                    .await,
                Err(UseCaseError::Forbidden("owner"))
            ));
        }
        assert!(!world.store.closings()[0].is_reopened());
    }

    #[tokio::test]
    async fn the_audit_keeps_the_closing_before_and_after_with_the_reason_as_personal() {
        let world = World::new();
        closed(&world).await;

        usecase(&world)
            .handle(
                &world.owner_with_name(),
                request(&world, Some("Faltou a saída do dia 16")),
            )
            .await
            .unwrap();

        let action = &world.store.actions()[1];
        assert_eq!(action.entity, "time_sheet_closing");
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert!(before["reopened_at"].is_null());
        assert!(before["reopen_reason"].is_null());
        assert!(!after["reopened_at"].is_null());
        assert_eq!(after["reopen_reason"], "Faltou a saída do dia 16");
        assert_eq!(after["reopened_by"], serde_json::json!(world.manager_user));
        assert!(action.subject_ids.contains(&world.jose_user));
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
    }

    #[tokio::test]
    async fn a_reopened_month_takes_adjustments_again() {
        let world = World::new();
        let day = last_month().first_day() + Duration::days(10);
        closed(&world).await;
        let add = AddPunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        );
        let adding = || AddPunchRequest {
            retry: None,
            employee_id: world.jose.id(),
            punched_at: Some(at(day, "17:30")),
            reason: Some("Esqueceu de bater a saída".to_string()),
        };
        let refused = add.handle(&owner(world.company_id), adding()).await;

        usecase(&world)
            .handle(&owner(world.company_id), request(&world, Some("Ajuste")))
            .await
            .unwrap();
        let accepted = add.handle(&owner(world.company_id), adding()).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "month_closed",
                ..
            }))
        ));
        assert!(accepted.is_ok());
    }

    #[tokio::test]
    async fn reopening_twice_finds_no_closed_month() {
        let world = World::new();
        closed(&world).await;
        let usecase = usecase(&world);

        usecase
            .handle(&owner(world.company_id), request(&world, Some("Ajuste")))
            .await
            .unwrap();
        let again = usecase
            .handle(&owner(world.company_id), request(&world, Some("Outra vez")))
            .await;

        assert!(matches!(
            again,
            Err(UseCaseError::NotFound("time_sheet_closing"))
        ));
    }

    #[tokio::test]
    async fn another_company_a_key_or_a_reader_cannot_reopen() {
        let world = World::new();
        closed(&world).await;
        let usecase = usecase(&world);

        let elsewhere = usecase
            .handle(&owner(Uuid::now_v7()), request(&world, Some("Ajuste")))
            .await;
        let key = usecase
            .handle(
                &integration(world.company_id, &["time_punch:update"]),
                request(&world, Some("Ajuste")),
            )
            .await;
        let reader = usecase
            .handle(
                &member(world.company_id, &["time_punch:read"]),
                request(&world, Some("Ajuste")),
            )
            .await;

        assert!(matches!(elsewhere, Err(UseCaseError::NotFound("employee"))));
        assert!(matches!(key, Err(UseCaseError::Forbidden("user"))));
        assert!(matches!(reader, Err(UseCaseError::Forbidden("owner"))));
        assert!(!world.store.closings()[0].is_reopened());
    }
}
