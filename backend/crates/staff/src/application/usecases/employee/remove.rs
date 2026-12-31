use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{EmployeeLabels, PERSONAL_FIELDS, SalaryPorts, employee_json};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::time_clock_limits::TimeClockLimits;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::usecases::{rule, subjects};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::month::Month;

pub const HAS_RECORDS_MESSAGE: &str = "O funcionário já tem marcações de ponto. Use Desligar.";

pub struct RemoveEmployeeRequest {
    pub id: Uuid,
}

pub struct RemoveEmployeeResponse {
    pub data: Employee,
    pub labels: EmployeeLabels,
    /// Months whose withdrawal started (the API's `canceled_months`).
    pub withdrawn_months: Vec<Month>,
}

pub struct RemoveEmployeeUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
    salary: SalaryPorts,
    time_clock_limits: Option<Arc<dyn TimeClockLimits>>,
}

impl RemoveEmployeeUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        time_punch_repository: Arc<dyn TimePunchRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        membership_directory: Arc<dyn MembershipDirectory>,
        salary: SalaryPorts,
    ) -> Self {
        Self {
            employee_repository,
            time_punch_repository,
            partner_directory,
            membership_directory,
            salary,
            time_clock_limits: None,
        }
    }

    /// Tells the limits of the time clock's invitation when the account of a release changes.
    pub fn with_time_clock_limits(self, limits: Arc<dyn TimeClockLimits>) -> Self {
        Self {
            time_clock_limits: Some(limits),
            ..self
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveEmployeeRequest,
    ) -> Result<RemoveEmployeeResponse, UseCaseError> {
        actor.require("employee:delete")?;

        let mut employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        if self
            .time_punch_repository
            .has_punches(actor.company_id(), employee.id())
            .await?
        {
            return Err(rule("employee_has_records", HAS_RECORDS_MESSAGE));
        }
        let before = employee.clone();
        employee.remove();

        let action =
            ActionPerformed::new(actor, "staff.employee.remove", "employee", employee.id())
                .before(employee_json(&before))
                .after(employee_json(&employee))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids(subjects(&employee));
        let now = self.salary.now();
        let today = date_of(now);
        let effects = self
            .salary
            .ledger
            .save(&employee, &[action], &LedgerCommand::Remove, actor, now)
            .await?;
        employee.mark_saved();
        if let Some(limits) = &self.time_clock_limits {
            limits.linked(actor.company_id(), employee.id(), None);
        }

        let labels = EmployeeLabels::load(
            self.employee_repository.as_ref(),
            self.partner_directory.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&employee],
            today,
        )
        .await?
        .for_actor(actor)
        .with_salary(self.salary.finance.as_ref(), actor, &[&employee])
        .await?;
        Ok(RemoveEmployeeResponse {
            data: employee,
            labels,
            withdrawn_months: effects.withdrawn_months,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, at, days_ago, member, owner, rule_code};

    fn usecase(world: &World) -> RemoveEmployeeUseCase {
        RemoveEmployeeUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            world.salary_ports_now(),
        )
    }

    #[tokio::test]
    async fn removes_an_employee_without_punches() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:delete"]),
                RemoveEmployeeRequest {
                    id: world.maria.id(),
                },
            )
            .await
            .unwrap();

        assert!(response.data.deleted_at().is_some());
        assert!(world.store.employee(world.maria.id()).unwrap().is_removed());
        assert_eq!(world.store.actions()[0].action, "staff.employee.remove");
    }

    #[tokio::test]
    async fn an_employee_with_punches_is_terminated_not_removed() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(1), "07:58"));
        world
            .store
            .update_punch(punch.id(), |punch| punch.disregard().unwrap());

        assert_eq!(
            rule_code(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        RemoveEmployeeRequest {
                            id: world.jose.id()
                        }
                    )
                    .await
            ),
            "employee_has_records"
        );
    }

    #[tokio::test]
    async fn an_employee_with_a_closed_month_is_terminated_not_removed() {
        let world = World::new();
        world.close_month(&world.maria, "2026-10");
        let request = || RemoveEmployeeRequest {
            id: world.maria.id(),
        };
        let actor = owner(world.company_id);

        let refused = usecase(&world).handle(&actor, request()).await;

        assert_eq!(rule_code(refused), "employee_has_records");
        assert!(!world.store.employee(world.maria.id()).unwrap().is_removed());
        world.store.update_closing(0, |closing| {
            closing
                .reopen(world.manager_user, Some("Fechado por engano"))
                .unwrap();
        });
        assert!(usecase(&world).handle(&actor, request()).await.is_ok());
    }

    #[tokio::test]
    async fn requires_employee_delete_in_the_company() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["employee:update"]),
                    RemoveEmployeeRequest {
                        id: world.maria.id()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("employee:delete"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    RemoveEmployeeRequest {
                        id: world.maria.id()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }

    #[tokio::test]
    async fn the_audit_keeps_the_employee_before_and_after_the_removal() {
        let world = World::new();

        usecase(&world)
            .handle(
                &owner(world.company_id),
                RemoveEmployeeRequest {
                    id: world.maria.id(),
                },
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "employee");
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["deleted_at"].is_null());
        assert_eq!(action.personal_fields, ["/job_title", "/notes"]);
        assert!(action.subject_ids.contains(&world.maria.partner_id()));
    }

    #[tokio::test]
    async fn a_removed_employee_leaves_the_lists_and_is_removed_only_once() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);
        let request = || RemoveEmployeeRequest {
            id: world.maria.id(),
        };

        usecase.handle(&actor, request()).await.unwrap();
        let again = usecase.handle(&actor, request()).await;

        assert!(matches!(again, Err(UseCaseError::NotFound("employee"))));
    }

    #[tokio::test]
    async fn the_partner_of_a_removed_employee_can_be_registered_again() {
        use crate::application::usecases::employee::register::{
            RegisterEmployeeRequest, RegisterEmployeeUseCase,
        };
        let world = World::new();
        usecase(&world)
            .handle(
                &owner(world.company_id),
                RemoveEmployeeRequest {
                    id: world.maria.id(),
                },
            )
            .await
            .unwrap();

        let again = RegisterEmployeeUseCase::new(
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            world.salary_ports_now(),
        )
        .handle(
            &owner(world.company_id),
            RegisterEmployeeRequest {
                partner_id: world.maria.partner_id(),
                kind: Some("registered".to_string()),
                user_id: None,
                job_title: Some("Serviços gerais".to_string()),
                admitted_on: Some(world.maria.admitted_on()),
                notes: None,
                salary: Some(250_000),
                pay_day: None,
                salary_category_id: Some(world.salary_category),
                previous_month_paid: Some(true),
                expected_to_punch: None,
                cost_center_id: None,
            },
        )
        .await;

        assert!(again.is_ok());
    }

    #[tokio::test]
    async fn the_answer_hides_the_document_without_employee_read() {
        let hidden_world = World::new();
        let shown_world = World::new();

        let hidden = usecase(&hidden_world)
            .handle(
                &member(hidden_world.company_id, &["employee:delete"]),
                RemoveEmployeeRequest {
                    id: hidden_world.maria.id(),
                },
            )
            .await
            .unwrap();
        let shown = usecase(&shown_world)
            .handle(
                &member(
                    shown_world.company_id,
                    &["employee:delete", "employee:read"],
                ),
                RemoveEmployeeRequest {
                    id: shown_world.maria.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(
            hidden
                .labels
                .partner_document(hidden_world.maria.partner_id()),
            None
        );
        assert!(
            shown
                .labels
                .partner_document(shown_world.maria.partner_id())
                .is_some()
        );
    }
}
