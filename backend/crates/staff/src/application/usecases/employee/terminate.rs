use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{EmployeeLabels, PERSONAL_FIELDS, SalaryPorts, employee_json, punch_span};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::usecases::salary::{
    access, months_with_payment, paid_reference_months, pending_is_a_conflict,
};
use crate::application::usecases::subjects;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::month::Month;

pub struct TerminateEmployeeRequest {
    pub id: Uuid,
    pub terminated_on: Option<NaiveDate>,
}

pub struct TerminateEmployeeResponse {
    pub data: Employee,
    pub labels: EmployeeLabels,
    /// Months whose withdrawal started (the API's `canceled_months`).
    pub withdrawn_months: Vec<Month>,
}

pub struct TerminateEmployeeUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
    salary: SalaryPorts,
}

impl TerminateEmployeeUseCase {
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
        // Decision 7 keeps terminating free; moving a termination later on a salaried
        // employee launches months again, so it is a salary write (Maestro 2026-11-05).
        access::require_schedule_change(
            actor,
            &access::ScheduleChange {
                has_salary: before.salary().is_some(),
                admission_changed: false,
                termination_reopened: request.terminated_on.is_some_and(|requested| {
                    access::reopens_termination(before.terminated_on(), Some(requested))
                }),
            },
        )?;
        let span = punch_span(self.time_punch_repository.as_ref(), &employee).await?;
        employee.terminate(request.terminated_on, span)?;
        let same_person = self
            .employee_repository
            .of_partner(actor.company_id(), employee.partner_id())
            .await?;
        employee.check_overlap(&same_person)?;

        let action =
            ActionPerformed::new(actor, "staff.employee.terminate", "employee", employee.id())
                .before(employee_json(&before))
                .after(employee_json(&employee))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids(subjects(&employee));
        let now = self.salary.now();
        let today = date_of(now);
        let paid = paid_reference_months(self.salary.finance.as_ref(), &employee, today).await?;
        let with_payment = months_with_payment(self.salary.finance.as_ref(), &employee).await?;
        let effects = self
            .salary
            .ledger
            .save(
                &employee,
                &[action],
                &LedgerCommand::Reconcile {
                    today,
                    retry_rejected: false,
                    paid,
                    with_payment,
                    raise: None,
                },
                actor,
                now,
            )
            .await
            .map_err(pending_is_a_conflict)?;
        employee.mark_saved();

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
        Ok(TerminateEmployeeResponse {
            data: employee,
            labels,
            withdrawn_months: effects.withdrawn_months,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        FULL_WEEK, World, at, date, days_ago, invalid_field, member, owner, rule_code,
    };
    use crate::enterprise::value_objects::employment_kind::EmploymentStatus;

    fn usecase(world: &World) -> TerminateEmployeeUseCase {
        TerminateEmployeeUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            world.salary_ports_now(),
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
    async fn a_last_day_that_changes_a_closed_month_is_refused() {
        let world = World::new();
        world.schedule(&world.jose, "2025-01-01", FULL_WEEK);
        world.close_month(&world.jose, "2025-01");
        let usecase = usecase(&world);
        let actor = owner(world.company_id);
        let on = |day: &str| TerminateEmployeeRequest {
            id: world.jose.id(),
            terminated_on: Some(date(day)),
        };

        let refused = usecase.handle(&actor, on("2025-01-30")).await;

        assert_eq!(rule_code(refused), "month_closed");
        assert!(world.store.actions().is_empty());
        assert!(usecase.handle(&actor, on("2025-01-31")).await.is_ok());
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
    async fn a_termination_past_the_next_records_admission_is_invalid() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-01-31")), None).unwrap()
        });
        let mut later = Employee::new(crate::enterprise::entities::employee::NewEmployee {
            company_id: world.company_id,
            partner_id: world.jose.partner_id(),
            kind: Some("day_laborer"),
            user_id: None,
            job_title: Some("Colheita"),
            admitted_on: Some(date("2025-03-01")),
            notes: None,
        })
        .unwrap();
        later.terminate(Some(date("2025-04-30")), None).unwrap();
        world.store.add_employee(later);
        let usecase = usecase(&world);
        let actor = owner(world.company_id);
        let terminate = |terminated_on: &str| TerminateEmployeeRequest {
            id: world.jose.id(),
            terminated_on: Some(date(terminated_on)),
        };

        let overlapping = usecase.handle(&actor, terminate("2025-03-01")).await;
        let before_it = usecase.handle(&actor, terminate("2025-02-28")).await;

        assert_eq!(invalid_field(overlapping), "terminated_on");
        assert!(before_it.is_ok());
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

    #[tokio::test]
    async fn the_audit_keeps_the_employee_before_and_after_with_the_personal_texts() {
        let world = World::new();

        usecase(&world)
            .handle(
                &owner(world.company_id),
                TerminateEmployeeRequest {
                    id: world.jose.id(),
                    terminated_on: Some(date("2025-01-31")),
                },
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "employee");
        assert_eq!(action.entity_id, world.jose.id());
        let before = action.before.as_ref().unwrap();
        let after = action.after.as_ref().unwrap();
        assert!(before["terminated_on"].is_null());
        assert_eq!(after["terminated_on"], "2025-01-31");
        assert_eq!(after["job_title"], "Operador de secador");
        assert_eq!(action.personal_fields, ["/job_title", "/notes"]);
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
        assert!(action.subject_ids.contains(&world.jose_user));
    }

    #[tokio::test]
    async fn the_admission_day_and_the_last_punch_day_are_valid_last_days() {
        let world = World::new();
        world.punch(&world.jose, at(date("2026-09-30"), "23:59"));
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let on_the_last_punch = usecase
            .handle(
                &actor,
                TerminateEmployeeRequest {
                    id: world.jose.id(),
                    terminated_on: Some(date("2026-09-30")),
                },
            )
            .await;
        let on_the_admission = usecase
            .handle(
                &actor,
                TerminateEmployeeRequest {
                    id: world.maria.id(),
                    terminated_on: Some(world.maria.admitted_on()),
                },
            )
            .await;

        assert!(on_the_last_punch.is_ok());
        assert!(on_the_admission.is_ok());
    }

    #[tokio::test]
    async fn another_companys_or_a_removed_employee_is_not_found() {
        let world = World::new();
        world
            .store
            .update_employee(world.maria.id(), |maria| maria.remove());
        let request = |id| TerminateEmployeeRequest {
            id,
            terminated_on: Some(date("2025-01-31")),
        };

        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), request(world.jose.id()))
                .await,
            Err(UseCaseError::NotFound("employee"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(&owner(world.company_id), request(world.maria.id()))
                .await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }

    #[tokio::test]
    async fn a_terminated_employee_can_be_terminated_again_on_another_date() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);
        let on = |terminated_on| TerminateEmployeeRequest {
            id: world.jose.id(),
            terminated_on: Some(date(terminated_on)),
        };

        usecase.handle(&actor, on("2025-01-31")).await.unwrap();
        let changed = usecase.handle(&actor, on("2025-02-28")).await.unwrap();

        assert_eq!(changed.data.terminated_on(), Some(date("2025-02-28")));
        assert_eq!(changed.data.version(), 3);
        assert_eq!(world.store.actions().len(), 2);
    }

    #[tokio::test]
    async fn the_answer_hides_the_document_and_phone_without_employee_read() {
        let world = World::new();
        let request = || TerminateEmployeeRequest {
            id: world.jose.id(),
            terminated_on: Some(date("2025-01-31")),
        };

        let hidden = usecase(&world)
            .handle(&member(world.company_id, &["employee:update"]), request())
            .await
            .unwrap();
        let shown = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:update", "employee:read"]),
                request(),
            )
            .await
            .unwrap();

        assert_eq!(
            hidden.labels.partner_document(world.jose.partner_id()),
            None
        );
        assert_eq!(hidden.labels.user_phone(world.jose_user), None);
        assert!(
            hidden
                .labels
                .partner_name(world.jose.partner_id())
                .is_some()
        );
        assert!(
            shown
                .labels
                .partner_document(world.jose.partner_id())
                .is_some()
        );
        assert_eq!(
            shown.labels.user_phone(world.jose_user),
            Some("14999999999")
        );
    }
}
