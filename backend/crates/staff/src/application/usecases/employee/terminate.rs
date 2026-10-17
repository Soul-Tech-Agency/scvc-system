use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{EmployeeLabels, PERSONAL_FIELDS, employee_json, punch_span};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::usecases::{subjects, today};
use crate::enterprise::entities::employee::Employee;

pub struct TerminateEmployeeRequest {
    pub id: Uuid,
    pub terminated_on: Option<NaiveDate>,
}

pub struct TerminateEmployeeResponse {
    pub data: Employee,
    pub labels: EmployeeLabels,
}

pub struct TerminateEmployeeUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl TerminateEmployeeUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        time_punch_repository: Arc<dyn TimePunchRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            employee_repository,
            time_punch_repository,
            partner_directory,
            membership_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: TerminateEmployeeRequest,
    ) -> Result<TerminateEmployeeResponse, UseCaseError> {
        actor.require("employee:update")?;

        let mut employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let before = employee.clone();
        let span = punch_span(self.time_punch_repository.as_ref(), &employee).await?;
        employee.terminate(request.terminated_on, span)?;

        let action =
            ActionPerformed::new(actor, "staff.employee.terminate", "employee", employee.id())
                .before(employee_json(&before))
                .after(employee_json(&employee))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids(subjects(&employee));
        self.employee_repository.save(&employee, &action).await?;
        employee.mark_saved();

        let labels = EmployeeLabels::load(
            self.partner_directory.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&employee],
            today(),
        )
        .await?;
        Ok(TerminateEmployeeResponse {
            data: employee,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, date, days_ago, invalid_field, member, owner,
    };
    use crate::enterprise::value_objects::employment_kind::EmploymentStatus;

    fn usecase(world: &World) -> TerminateEmployeeUseCase {
        TerminateEmployeeUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
        )
    }

    #[tokio::test]
    async fn terminates_keeping_the_linked_account_and_the_records() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-01-10"), "07:58"));

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:update"]),
                TerminateEmployeeRequest {
                    id: world.jose.id(),
                    terminated_on: Some(date("2025-01-31")),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.terminated_on(), Some(date("2025-01-31")));
        assert_eq!(response.data.user_id(), Some(world.jose_user));
        assert_eq!(
            response.data.status(response.labels.today()),
            EmploymentStatus::Terminated
        );
        assert_eq!(world.store.punches().len(), 1);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.employee.terminate");
        assert!(action.subject_ids.contains(&world.jose_user));
    }

    #[tokio::test]
    async fn a_termination_today_or_later_keeps_him_active_until_then() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                TerminateEmployeeRequest {
                    id: world.jose.id(),
                    terminated_on: Some(days_ago(0)),
                },
            )
            .await
            .unwrap();

        assert_eq!(
            response.data.status(response.labels.today()),
            EmploymentStatus::Active
        );
    }

    #[tokio::test]
    async fn a_date_before_the_admission_or_the_last_punch_or_missing_is_invalid() {
        let world = World::new();
        world.punch(&world.jose, at(date("2026-09-30"), "07:58"));
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        for terminated_on in [Some(date("2024-02-29")), Some(date("2026-09-29")), None] {
            assert_eq!(
                invalid_field(
                    usecase
                        .handle(
                            &actor,
                            TerminateEmployeeRequest {
                                id: world.jose.id(),
                                terminated_on,
                            }
                        )
                        .await
                ),
                "terminated_on"
            );
        }
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_disregarded_last_punch_does_not_hold_the_termination() {
        let world = World::new();
        world.punch(&world.jose, at(date("2026-09-29"), "07:58"));
        let late = world.punch(&world.jose, at(date("2026-09-30"), "07:58"));
        world
            .store
            .update_punch(late.id(), |punch| punch.disregard().unwrap());

        assert!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    TerminateEmployeeRequest {
                        id: world.jose.id(),
                        terminated_on: Some(date("2026-09-29")),
                    }
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn requires_employee_update() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["employee:delete"]),
                    TerminateEmployeeRequest {
                        id: world.jose.id(),
                        terminated_on: Some(date("2025-01-31")),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("employee:update"))
        ));
    }
}
