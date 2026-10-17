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
        actor.require("time_punch:update")?;
        let user_id = actor.caller().require_user()?;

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
    use crate::application::usecases::fixtures::{World, days_ago, invalid_field, owner};
    use crate::application::usecases::time_sheet::close::{
        CloseTimeSheetRequest, CloseTimeSheetUseCase,
    };

    fn last_month() -> Month {
        Month::of(Month::of(days_ago(0)).first_day() - Duration::days(1))
    }

    async fn closed(world: &World) {
        CloseTimeSheetUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &owner(world.company_id),
            CloseTimeSheetRequest {
                employee_id: world.jose.id(),
                month: last_month().label(),
                signed_on: Some(days_ago(0)),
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
                &world.manager(&["time_punch:update"]),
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
    async fn the_employee_never_reopens() {
        let world = World::new();
        closed(&world).await;

        assert!(matches!(
            usecase(&world)
                .handle(&world.jose_actor(), request(&world, Some("Ajuste")))
                .await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
    }
}
