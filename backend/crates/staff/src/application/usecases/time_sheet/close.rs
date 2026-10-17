use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{closing_json, closing_names};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::usecases::{conflict, subjects, today};
use crate::enterprise::entities::time_sheet_closing::{NewClosing, TimeSheetClosing};
use crate::enterprise::value_objects::month::Month;

pub struct CloseTimeSheetRequest {
    pub employee_id: Uuid,
    pub month: String,
    pub signed_on: Option<NaiveDate>,
}

pub struct CloseTimeSheetResponse {
    pub data: TimeSheetClosing,
    pub names: HashMap<Uuid, String>,
}

pub struct CloseTimeSheetUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_sheet_closing_repository: Arc<dyn TimeSheetClosingRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl CloseTimeSheetUseCase {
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
        request: CloseTimeSheetRequest,
    ) -> Result<CloseTimeSheetResponse, UseCaseError> {
        actor.require("time_punch:update")?;
        let user_id = actor.caller().require_user()?;

        let month = Month::parse(&request.month)?;
        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.employee_id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let closing = TimeSheetClosing::new(
            NewClosing {
                company_id: actor.company_id(),
                employee_id: employee.id(),
                month,
                signed_on: request.signed_on,
                closed_by: user_id,
            },
            today(),
        )?;
        if self
            .time_sheet_closing_repository
            .find_open(actor.company_id(), employee.id(), month)
            .await?
            .is_some()
        {
            return Err(conflict("month_already_closed", "Este mês já foi fechado."));
        }

        let action = ActionPerformed::new(
            actor,
            "staff.time_sheet_closing.register",
            "time_sheet_closing",
            closing.id(),
        )
        .after(closing_json(&closing))
        .subject_ids(subjects(&employee));
        self.time_sheet_closing_repository
            .register(&closing, &action)
            .await?;

        let names = closing_names(self.membership_directory.as_ref(), Some(&closing)).await?;
        Ok(CloseTimeSheetResponse {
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
        World, conflict_code, days_ago, integration, invalid_field, member, owner, rule_code,
    };

    fn usecase(world: &World) -> CloseTimeSheetUseCase {
        CloseTimeSheetUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
    }

    fn last_month() -> Month {
        let first = Month::of(days_ago(0)).first_day();
        Month::of(first - Duration::days(1))
    }

    fn request(world: &World, month: Month, signed_on: NaiveDate) -> CloseTimeSheetRequest {
        CloseTimeSheetRequest {
            employee_id: world.jose.id(),
            month: month.label(),
            signed_on: Some(signed_on),
        }
    }

    #[tokio::test]
    async fn closes_an_ended_month_with_the_signature_date() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &world.manager(&["time_punch:update"]),
                request(&world, last_month(), days_ago(0)),
            )
            .await
            .unwrap();

        assert_eq!(response.data.month(), last_month());
        assert_eq!(response.data.signed_on(), days_ago(0));
        assert_eq!(
            response.names.get(&world.manager_user).map(String::as_str),
            Some("Ana Gestora")
        );
        assert_eq!(world.store.closings().len(), 1);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.time_sheet_closing.register");
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
    }

    #[tokio::test]
    async fn the_current_month_is_not_closed() {
        let world = World::new();

        assert_eq!(
            rule_code(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        request(&world, Month::of(days_ago(0)), days_ago(0))
                    )
                    .await
            ),
            "month_not_ended"
        );
    }

    #[tokio::test]
    async fn a_punch_recorded_after_the_closing_took_its_time_makes_the_closing_retry() {
        let world = World::new();
        world.punch(&world.jose, chrono::Utc::now() + Duration::minutes(1));

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                request(&world, last_month(), days_ago(0)),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Conflict(_)
            ))
        ));
        assert!(world.store.closings().is_empty());
    }

    #[tokio::test]
    async fn closing_twice_is_a_conflict() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        usecase
            .handle(&actor, request(&world, last_month(), days_ago(0)))
            .await
            .unwrap();

        assert_eq!(
            conflict_code(
                usecase
                    .handle(&actor, request(&world, last_month(), days_ago(0)))
                    .await
            ),
            "month_already_closed"
        );
    }

    #[tokio::test]
    async fn a_signature_before_the_months_end_or_in_the_future_is_invalid() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        for signed_on in [last_month().last_day() - Duration::days(1), days_ago(-1)] {
            assert_eq!(
                invalid_field(
                    usecase
                        .handle(&actor, request(&world, last_month(), signed_on))
                        .await
                ),
                "signed_on"
            );
        }
    }

    #[tokio::test]
    async fn only_a_user_with_time_punch_update_closes() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.jose_actor(),
                    request(&world, last_month(), days_ago(0))
                )
                .await,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &integration(world.company_id, &["time_punch:update"]),
                    request(&world, last_month(), days_ago(0))
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }

    #[tokio::test]
    async fn the_audit_has_no_before_and_keeps_the_month_and_the_signature() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &world.manager(&["time_punch:update"]),
                request(&world, last_month(), days_ago(0)),
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "time_sheet_closing");
        assert_eq!(action.entity_id, response.data.id());
        assert!(action.before.is_none());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["month"], serde_json::json!(last_month().first_day()));
        assert_eq!(after["signed_on"], serde_json::json!(days_ago(0)));
        assert_eq!(after["closed_by"], serde_json::json!(world.manager_user));
        assert!(after["reopened_at"].is_null());
        assert!(action.subject_ids.contains(&world.jose_user));
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
    }

    #[tokio::test]
    async fn the_last_day_of_the_month_is_a_valid_signature_date() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                request(&world, last_month(), last_month().last_day()),
            )
            .await;

        assert!(response.is_ok());
    }

    #[tokio::test]
    async fn a_missing_signature_or_a_bad_month_is_invalid_on_its_field() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let without_signature = usecase
            .handle(
                &actor,
                CloseTimeSheetRequest {
                    signed_on: None,
                    ..request(&world, last_month(), days_ago(0))
                },
            )
            .await;
        let bad_month = usecase
            .handle(
                &actor,
                CloseTimeSheetRequest {
                    month: "10/2025".to_string(),
                    ..request(&world, last_month(), days_ago(0))
                },
            )
            .await;

        assert_eq!(invalid_field(without_signature), "signed_on");
        assert_eq!(invalid_field(bad_month), "month");
        assert!(world.store.closings().is_empty());
    }

    #[tokio::test]
    async fn another_companys_or_a_removed_employee_is_not_found() {
        let world = World::new();
        world
            .store
            .update_employee(world.maria.id(), |maria| maria.remove());
        let usecase = usecase(&world);

        let elsewhere = usecase
            .handle(
                &owner(Uuid::now_v7()),
                request(&world, last_month(), days_ago(0)),
            )
            .await;
        let removed = usecase
            .handle(
                &owner(world.company_id),
                CloseTimeSheetRequest {
                    employee_id: world.maria.id(),
                    ..request(&world, last_month(), days_ago(0))
                },
            )
            .await;

        assert!(matches!(elsewhere, Err(UseCaseError::NotFound("employee"))));
        assert!(matches!(removed, Err(UseCaseError::NotFound("employee"))));
    }

    #[tokio::test]
    async fn a_month_far_in_the_future_has_not_ended_either() {
        let world = World::new();

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                CloseTimeSheetRequest {
                    month: "2999-01".to_string(),
                    ..request(&world, last_month(), days_ago(0))
                },
            )
            .await;

        assert_eq!(rule_code(result), "month_not_ended");
    }

    #[tokio::test]
    async fn a_member_with_only_the_read_permission_cannot_close() {
        let world = World::new();

        let result = usecase(&world)
            .handle(
                &member(world.company_id, &["time_punch:read"]),
                request(&world, last_month(), days_ago(0)),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
    }
}
