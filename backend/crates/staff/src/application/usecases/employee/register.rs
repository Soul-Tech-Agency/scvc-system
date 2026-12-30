use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    EmployeeLabels, PERSONAL_FIELDS, SalaryPorts, account_taken, check_account, check_cost_center,
    employee_exists, employee_json,
};
use crate::application::ports::cost_center_directory::CostCenterDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::salary::{
    access, check_category, first_set, paid_reference_months, salary_set_action,
};
use crate::application::usecases::{rule, subjects};
use crate::enterprise::entities::employee::{Employee, NewEmployee};
use crate::enterprise::entities::salary_launch::SalaryLaunch;
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::employment_kind::EmploymentKind;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::{SalaryChange, SalaryTerms};

pub struct RegisterEmployeeRequest {
    pub partner_id: Uuid,
    pub kind: Option<String>,
    pub user_id: Option<Uuid>,
    pub job_title: Option<String>,
    pub admitted_on: Option<NaiveDate>,
    pub notes: Option<String>,
    /// Cents; required for a Registrado or PJ (AC-18), refused for a Diarista.
    pub salary: Option<i64>,
    /// PJ only, 1 to 28.
    pub pay_day: Option<i64>,
    pub salary_category_id: Option<Uuid>,
    /// Whether the previous month, past its due date, was already paid. Required when there is
    /// one to ask about, and ignored otherwise (FOL F2b).
    pub previous_month_paid: Option<bool>,
    /// Whether he appears on the day view without a punch; `None` follows his kind.
    pub expected_to_punch: Option<bool>,
    /// His sector, a payroll cost center.
    pub cost_center_id: Option<Uuid>,
}

pub struct RegisterEmployeeResponse {
    pub data: Employee,
    pub labels: EmployeeLabels,
    /// The months requested with the register (normally the current and the next).
    pub launched: Vec<SalaryLaunch>,
}

pub struct RegisterEmployeeUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
    salary: SalaryPorts,
    cost_centers: Option<Arc<dyn CostCenterDirectory>>,
}

impl RegisterEmployeeUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        membership_directory: Arc<dyn MembershipDirectory>,
        salary: SalaryPorts,
    ) -> Self {
        Self {
            employee_repository,
            partner_directory,
            membership_directory,
            salary,
            cost_centers: None,
        }
    }

    pub fn with_cost_centers(mut self, cost_centers: Arc<dyn CostCenterDirectory>) -> Self {
        self.cost_centers = Some(cost_centers);
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterEmployeeRequest,
    ) -> Result<RegisterEmployeeResponse, UseCaseError> {
        actor.require("employee:create")?;
        if request.user_id.is_some() {
            actor.require("time_punch:update")?;
        }
        let kind = request
            .kind
            .as_deref()
            .map(str::trim)
            .and_then(|kind| EmploymentKind::parse(kind).ok());
        if kind.is_some_and(EmploymentKind::has_fixed_salary) {
            access::require_write(actor)?;
        }

        let now = self.salary.now();
        let today = date_of(now);
        let mut employee = Employee::new(NewEmployee {
            company_id: actor.company_id(),
            partner_id: request.partner_id,
            kind: request.kind.as_deref(),
            user_id: request.user_id,
            job_title: request.job_title.as_deref(),
            admitted_on: request.admitted_on,
            notes: request.notes.as_deref(),
        })?;
        employee.change_expected_to_punch(request.expected_to_punch);
        employee.change_cost_center(request.cost_center_id);
        employee.set_salary(SalaryTerms::apply(
            employee.kind(),
            None,
            &SalaryChange {
                amount: request.salary.map(Some),
                pay_day: request.pay_day.map(Some),
                category_id: request.salary_category_id.map(Some),
            },
            true,
            Month::of(today),
        )?);
        let partners = self
            .partner_directory
            .find(actor.company_id(), &[employee.partner_id()])
            .await?;
        let partner = partners
            .get(&employee.partner_id())
            .ok_or(UseCaseError::NotFound("partner"))?;
        if !partner.types.contains(&PartnerType::Employee) {
            return Err(rule(
                "partner_not_employee",
                "Marque esta pessoa como Funcionário no cadastro de parceiros.",
            ));
        }
        let same_person = self
            .employee_repository
            .of_partner(actor.company_id(), employee.partner_id())
            .await?;
        if same_person.iter().any(Employee::holds_uniqueness) {
            return Err(employee_exists());
        }
        employee.check_hire_overlap(&same_person)?;
        if let Some(user_id) = employee.user_id() {
            check_account(
                self.membership_directory.as_ref(),
                self.employee_repository.as_ref(),
                &employee,
                user_id,
            )
            .await?;
        }
        if let Some(cost_center_id) = employee.cost_center_id() {
            check_cost_center(
                self.cost_centers.as_deref(),
                actor.company_id(),
                cost_center_id,
            )
            .await?;
        }
        let mut previous_month = None;
        if let Some(terms) = employee.salary().copied() {
            let first = first_set(
                self.salary.finance.as_ref(),
                actor.company_id(),
                Some(employee.partner_id()),
                employee.admitted_on(),
                terms,
                today,
                request.previous_month_paid,
            )
            .await?
            .answered(request.previous_month_paid)?;
            previous_month = first.previous_month;
            employee.set_salary(Some(first.terms));
            check_category(
                self.salary.finance.as_ref(),
                actor.company_id(),
                terms.category_id(),
            )
            .await?;
        }

        let mut actions = vec![
            ActionPerformed::new(actor, "staff.employee.register", "employee", employee.id())
                .after(employee_json(&employee))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids(subjects(&employee)),
        ];
        if employee.salary().is_some() {
            actions.push(salary_set_action(actor, None, &employee, previous_month));
        }
        let paid = paid_reference_months(self.salary.finance.as_ref(), &employee, today).await?;
        let effects = self
            .salary
            .ledger
            .register(
                &employee,
                &actions,
                &LedgerCommand::Reconcile {
                    today,
                    retry_rejected: false,
                    paid,
                    with_payment: Default::default(),
                    raise: None,
                },
                actor,
                now,
            )
            .await
            .map_err(account_taken)?;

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
        Ok(RegisterEmployeeResponse {
            data: employee,
            labels,
            launched: effects.launched(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::cost_center_directory::FakeCostCenterDirectory;
    use crate::application::usecases::fixtures::{
        World, conflict_code, date, invalid_field, member, owner, rule_code, user,
    };
    use crate::enterprise::entities::salary_launch::SalaryLaunchStatus;
    use crate::enterprise::value_objects::employment_kind::{EmploymentKind, EmploymentStatus};

    const SALARY_WRITE: [&str; 3] = [
        "employee:create",
        "employee_payment:read",
        "employee_payment:create",
    ];

    fn usecase_on(world: &World, today: &str) -> RegisterEmployeeUseCase {
        RegisterEmployeeUseCase::new(
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            world.salary_ports(today),
        )
    }

    fn usecase(world: &World) -> RegisterEmployeeUseCase {
        usecase_on(world, "2026-11-04")
    }

    fn salaried(world: &World, partner_id: Uuid) -> RegisterEmployeeRequest {
        RegisterEmployeeRequest {
            kind: Some("registered".to_string()),
            salary: Some(250_000),
            salary_category_id: Some(world.salary_category),
            ..request(partner_id)
        }
    }

    fn request(partner_id: Uuid) -> RegisterEmployeeRequest {
        RegisterEmployeeRequest {
            partner_id,
            kind: Some("day_laborer".to_string()),
            user_id: None,
            job_title: Some("Operador de secador".to_string()),
            admitted_on: Some(date("2024-03-01")),
            notes: None,
            salary: None,
            pay_day: None,
            salary_category_id: None,
            previous_month_paid: None,
            expected_to_punch: None,
            cost_center_id: None,
        }
    }

    #[tokio::test]
    async fn registers_an_active_employee_of_a_partner_marked_funcionario() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &SALARY_WRITE),
                salaried(&world, world.carlos_partner),
            )
            .await
            .unwrap();

        assert_eq!(response.data.kind(), EmploymentKind::Registered);
        assert_eq!(
            response.data.status(response.labels.today()),
            EmploymentStatus::Active
        );
        assert_eq!(
            response.labels.partner_name(world.carlos_partner),
            Some("Carlos Pereira")
        );
        assert!(world.store.employee(response.data.id()).is_some());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.employee.register");
        assert_eq!(action.personal_fields, ["/job_title", "/notes"]);
        assert_eq!(action.subject_ids, [world.carlos_partner]);
        assert!(action.after.as_ref().unwrap().get("salary").is_none());
    }

    #[tokio::test]
    async fn a_registered_on_04_11_launches_november_on_07_11_and_december_on_05_12() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                salaried(&world, world.carlos_partner),
            )
            .await
            .unwrap();

        let launched: Vec<(String, NaiveDate, i64, SalaryLaunchStatus)> = response
            .launched
            .iter()
            .map(|launch| {
                (
                    launch.due_month().label(),
                    launch.due_on(),
                    launch.amount(),
                    launch.status(),
                )
            })
            .collect();
        assert_eq!(
            launched,
            [
                (
                    "2026-11".to_string(),
                    date("2026-11-07"),
                    250_000,
                    SalaryLaunchStatus::Requested
                ),
                (
                    "2026-12".to_string(),
                    date("2026-12-05"),
                    250_000,
                    SalaryLaunchStatus::Requested
                ),
            ]
        );
        assert_eq!(world.store.launches().len(), 2);
        let requests = world.store.events_of("EmployeeSalaryLaunchRequested");
        assert_eq!(requests.len(), 2);
        assert_eq!(
            requests[0].payload["partner_id"],
            serde_json::json!(world.carlos_partner)
        );
        assert_eq!(requests[0].payload["reference_month"], "2026-10-01");
        assert_eq!(requests[0].payload["due_on"], "2026-11-07");
        assert_eq!(requests[0].payload["amount"], 250_000);
        assert_eq!(
            requests[0].payload["category_id"],
            serde_json::json!(world.salary_category)
        );
        let actions = world.store.actions();
        assert_eq!(actions[1].action, "staff.employee.salary_set");
        assert_eq!(
            actions[1].read_permission.as_deref(),
            Some("employee_payment:read")
        );
        assert_eq!(actions[1].personal_fields, ["/amount", "/pay_day"]);
        assert_eq!(actions[1].after.as_ref().unwrap()["amount"], 250_000);
        assert_eq!(
            response.labels.category_name(world.salary_category),
            Some("Salários")
        );
    }

    #[tokio::test]
    async fn a_previous_month_not_paid_yet_is_launched_overdue_with_its_date() {
        let world = World::new();

        let response = usecase_on(&world, "2026-11-20")
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    previous_month_paid: Some(false),
                    ..salaried(&world, world.carlos_partner)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.launched[0].due_on(), date("2026-11-07"));
        assert_eq!(response.launched[1].due_on(), date("2026-12-05"));
        assert_eq!(response.data.salary().unwrap().informed_paid_month(), None);
        let after = world.store.actions()[1].after.clone().unwrap();
        assert_eq!(after["previous_month"], "2026-10");
        assert_eq!(after["previous_month_paid"], false);
    }

    #[tokio::test]
    async fn a_previous_month_already_paid_launches_nothing_overdue_and_is_recorded() {
        let world = World::new();

        let response = usecase_on(&world, "2026-11-20")
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    previous_month_paid: Some(true),
                    ..salaried(&world, world.carlos_partner)
                },
            )
            .await
            .unwrap();

        let due: Vec<NaiveDate> = response.launched.iter().map(SalaryLaunch::due_on).collect();
        assert_eq!(due, [date("2026-12-05"), date("2027-01-07")]);
        let terms = response.data.salary().unwrap();
        assert_eq!(terms.starts_month(), Month::parse("2026-12").unwrap());
        assert_eq!(
            terms.informed_paid_month(),
            Some(Month::parse("2026-10").unwrap())
        );
        let action = &world.store.actions()[1];
        assert_eq!(action.action, "staff.employee.salary_set");
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["previous_month"], "2026-10");
        assert_eq!(after["previous_month_paid"], true);
    }

    #[tokio::test]
    async fn a_previous_month_with_no_answer_is_refused_and_nothing_is_written() {
        let world = World::new();

        let refused = usecase_on(&world, "2026-11-20")
            .handle(
                &owner(world.company_id),
                salaried(&world, world.carlos_partner),
            )
            .await;

        match refused {
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule { code, message })) => {
                assert_eq!(code, "previous_month_unanswered");
                assert_eq!(
                    message,
                    "Diga se o salário de 10/2026, que venceu em 07/11/2026, já foi pago."
                );
            }
            other => panic!("expected the question, got {:?}", other.err()),
        }
        assert!(world.store.actions().is_empty());
        assert!(world.store.launches().is_empty());
    }

    #[tokio::test]
    async fn a_month_due_today_or_later_is_launched_whatever_the_answer() {
        for today in ["2026-11-04", "2026-11-07"] {
            let world = World::new();

            let response = usecase_on(&world, today)
                .handle(
                    &owner(world.company_id),
                    RegisterEmployeeRequest {
                        previous_month_paid: Some(true),
                        ..salaried(&world, world.carlos_partner)
                    },
                )
                .await
                .unwrap();

            assert_eq!(response.launched[0].due_on(), date("2026-11-07"));
            let after = world.store.actions()[1].after.clone().unwrap();
            assert!(after.get("previous_month").is_none());
        }
    }

    #[tokio::test]
    async fn keeps_the_choice_of_showing_without_punches() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    expected_to_punch: Some(true),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.expected_to_punch(), Some(true));
        let after = world.store.actions()[0].after.clone().unwrap();
        assert_eq!(after["expected_to_punch"], true);
    }

    #[tokio::test]
    async fn keeps_the_sector_and_refuses_one_the_company_does_not_have() {
        let world = World::new();
        let sector = Uuid::now_v7();
        let theirs = Uuid::now_v7();
        let usecase = usecase(&world).with_cost_centers(Arc::new(FakeCostCenterDirectory(vec![
            (world.company_id, sector),
            (Uuid::now_v7(), theirs),
        ])));
        let of = |cost_center_id| RegisterEmployeeRequest {
            cost_center_id: Some(cost_center_id),
            ..request(world.carlos_partner)
        };

        let refused = usecase.handle(&owner(world.company_id), of(theirs)).await;
        let response = usecase
            .handle(&owner(world.company_id), of(sector))
            .await
            .unwrap();

        assert!(matches!(
            refused.err(),
            Some(UseCaseError::NotFound("cost_center"))
        ));
        assert_eq!(response.data.cost_center_id(), Some(sector));
        assert_eq!(world.store.actions().len(), 1);
        let after = world.store.actions()[0].after.clone().unwrap();
        assert_eq!(after["cost_center_id"], sector.to_string());
    }

    #[tokio::test]
    async fn a_pj_is_registered_with_his_pay_day() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    kind: Some("contractor".to_string()),
                    salary: Some(400_000),
                    pay_day: Some(10),
                    admitted_on: Some(date("2026-11-01")),
                    ..salaried(&world, world.carlos_partner)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.kind(), EmploymentKind::Contractor);
        assert_eq!(response.data.salary().unwrap().pay_day(), Some(10));
        // Admitted in November: November's salary is due on 10/12, December's on 10/01.
        assert_eq!(response.launched[0].due_on(), date("2026-12-10"));
        assert_eq!(response.launched[0].reference_month().label(), "2026-11");
        assert_eq!(response.launched[1].due_on(), date("2027-01-10"));
    }

    #[tokio::test]
    async fn the_salary_fields_are_checked_by_kind() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);
        let cases = [
            (
                RegisterEmployeeRequest {
                    salary: None,
                    ..salaried(&world, world.carlos_partner)
                },
                "salary",
            ),
            (
                RegisterEmployeeRequest {
                    salary: Some(0),
                    ..salaried(&world, world.carlos_partner)
                },
                "salary",
            ),
            (
                RegisterEmployeeRequest {
                    kind: Some("contractor".to_string()),
                    ..salaried(&world, world.carlos_partner)
                },
                "pay_day",
            ),
            (
                RegisterEmployeeRequest {
                    kind: Some("contractor".to_string()),
                    pay_day: Some(29),
                    ..salaried(&world, world.carlos_partner)
                },
                "pay_day",
            ),
            (
                RegisterEmployeeRequest {
                    pay_day: Some(5),
                    ..salaried(&world, world.carlos_partner)
                },
                "pay_day",
            ),
            (
                RegisterEmployeeRequest {
                    kind: Some("day_laborer".to_string()),
                    ..salaried(&world, world.carlos_partner)
                },
                "salary",
            ),
            (
                RegisterEmployeeRequest {
                    salary_category_id: None,
                    ..salaried(&world, world.carlos_partner)
                },
                "salary_category_id",
            ),
            (
                RegisterEmployeeRequest {
                    salary_category_id: Some(Uuid::now_v7()),
                    ..salaried(&world, world.carlos_partner)
                },
                "salary_category_id",
            ),
        ];
        for (request, field) in cases {
            assert_eq!(invalid_field(usecase.handle(&actor, request).await), field);
        }
        assert_eq!(
            rule_code(
                usecase
                    .handle(
                        &actor,
                        RegisterEmployeeRequest {
                            salary_category_id: Some(world.income_category),
                            ..salaried(&world, world.carlos_partner)
                        },
                    )
                    .await
            ),
            "category_kind_mismatch"
        );
        assert!(world.store.launches().is_empty());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_registered_or_pj_needs_employee_payment_read_and_create() {
        let world = World::new();
        let usecase = usecase(&world);

        for granted in [
            &["employee:create"][..],
            &["employee:create", "employee_payment:read"][..],
            &["employee:create", "employee_payment:create"][..],
        ] {
            for kind in ["registered", "contractor"] {
                assert!(matches!(
                    usecase
                        .handle(
                            &member(world.company_id, granted),
                            RegisterEmployeeRequest {
                                kind: Some(kind.to_string()),
                                pay_day: (kind == "contractor").then_some(10),
                                ..salaried(&world, world.carlos_partner)
                            },
                        )
                        .await,
                    Err(UseCaseError::Forbidden(_))
                ));
            }
        }
        assert!(
            usecase
                .handle(
                    &member(world.company_id, &["employee:create"]),
                    request(world.carlos_partner),
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn the_answer_hides_the_salary_without_employee_payment_read() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:create"]),
                request(world.carlos_partner),
            )
            .await
            .unwrap();
        let shown = usecase(&world)
            .handle(
                &owner(world.company_id),
                salaried(&world, world.pedro_partner),
            )
            .await;

        assert!(!response.labels.salary_visible());
        assert!(response.launched.is_empty());
        assert_eq!(rule_code(shown), "partner_not_employee");
    }

    #[tokio::test]
    async fn registers_a_diarista() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    job_title: Some("Colheita".to_string()),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.kind(), EmploymentKind::DayLaborer);
    }

    #[tokio::test]
    async fn a_partner_without_the_funcionario_type_is_refused() {
        let world = World::new();

        assert_eq!(
            rule_code(
                usecase(&world)
                    .handle(&owner(world.company_id), request(world.pedro_partner))
                    .await
            ),
            "partner_not_employee"
        );
    }

    #[tokio::test]
    async fn a_partner_of_another_company_or_removed_is_not_found() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(&owner(Uuid::now_v7()), request(world.carlos_partner))
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_second_active_employee_of_the_same_partner_is_a_conflict() {
        let world = World::new();

        assert_eq!(
            conflict_code(
                usecase(&world)
                    .handle(&owner(world.company_id), request(world.jose.partner_id()))
                    .await
            ),
            "employee_exists"
        );
    }

    #[tokio::test]
    async fn a_missing_kind_job_title_or_admission_is_invalid_on_its_field() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let cases = [
            (
                RegisterEmployeeRequest {
                    kind: None,
                    ..request(world.carlos_partner)
                },
                "kind",
            ),
            (
                RegisterEmployeeRequest {
                    job_title: None,
                    ..request(world.carlos_partner)
                },
                "job_title",
            ),
            (
                RegisterEmployeeRequest {
                    admitted_on: None,
                    ..request(world.carlos_partner)
                },
                "admitted_on",
            ),
        ];
        for (request, field) in cases {
            assert_eq!(invalid_field(usecase.handle(&actor, request).await), field);
        }
    }

    #[tokio::test]
    async fn a_rehire_is_admitted_after_the_last_termination() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2026-09-30")), None).unwrap()
        });

        let refused = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    admitted_on: Some(date("2026-09-30")),
                    ..request(world.jose.partner_id())
                },
            )
            .await;
        let rehired = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    admitted_on: Some(date("2026-10-01")),
                    ..request(world.jose.partner_id())
                },
            )
            .await
            .unwrap();

        assert_eq!(invalid_field(refused), "admitted_on");
        assert_ne!(rehired.data.id(), world.jose.id());
        assert!(world.store.employee(world.jose.id()).is_some());
    }

    #[tokio::test]
    async fn links_an_account_that_is_a_member_and_free() {
        let world = World::new();
        let user_id = world.manager_user;

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    user_id: Some(user_id),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.user_id(), Some(user_id));
        assert_eq!(response.labels.user_phone(user_id), Some("14977777777"));
        assert!(response.labels.user_is_member(user_id));
        assert_eq!(
            world.store.actions()[0].subject_ids.len(),
            2,
            "the partner and the user"
        );
    }

    #[tokio::test]
    async fn an_account_that_is_not_a_member_unknown_or_linked_is_refused() {
        let world = World::new();
        let with_user = |user_id: Uuid| RegisterEmployeeRequest {
            user_id: Some(user_id),
            ..request(world.carlos_partner)
        };
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        assert_eq!(
            rule_code(usecase.handle(&actor, with_user(world.outsider_user)).await),
            "not_a_member"
        );
        assert!(matches!(
            usecase.handle(&actor, with_user(Uuid::now_v7())).await,
            Err(UseCaseError::NotFound("user"))
        ));
        assert_eq!(
            conflict_code(usecase.handle(&actor, with_user(world.jose_user)).await),
            "employee_account_in_use"
        );
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn requires_employee_create() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["employee:read"]),
                    request(world.carlos_partner)
                )
                .await,
            Err(UseCaseError::Forbidden("employee:create"))
        ));
    }

    #[tokio::test]
    async fn the_audit_has_no_before_and_keeps_the_kind_the_dates_and_the_personal_texts() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    kind: Some("day_laborer".to_string()),
                    notes: Some("Safra".to_string()),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "employee");
        assert_eq!(action.entity_id, response.data.id());
        assert!(action.before.is_none());
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["kind"], "day_laborer");
        assert_eq!(after["partner_id"], serde_json::json!(world.carlos_partner));
        assert_eq!(after["admitted_on"], "2024-03-01");
        assert_eq!(after["notes"], "Safra");
        assert_eq!(action.personal_fields, ["/job_title", "/notes"]);
    }

    #[tokio::test]
    async fn the_audit_of_a_linked_account_has_both_the_partner_and_the_user() {
        let world = World::new();

        usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    user_id: Some(world.manager_user),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert!(action.subject_ids.contains(&world.carlos_partner));
        assert!(action.subject_ids.contains(&world.manager_user));
    }

    #[tokio::test]
    async fn an_unknown_kind_or_notes_above_the_limit_are_invalid_on_their_field() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let kind = usecase
            .handle(
                &actor,
                RegisterEmployeeRequest {
                    kind: Some("intern".to_string()),
                    ..request(world.carlos_partner)
                },
            )
            .await;
        let notes = usecase
            .handle(
                &actor,
                RegisterEmployeeRequest {
                    notes: Some("x".repeat(10_001)),
                    ..request(world.carlos_partner)
                },
            )
            .await;

        assert_eq!(invalid_field(kind), "kind");
        assert_eq!(invalid_field(notes), "notes");
        assert!(world.store.employees().len() == 3);
    }

    #[tokio::test]
    async fn the_answer_embeds_the_partner_name_and_document() {
        let world = World::new();

        let response = usecase(&world)
            .handle(&owner(world.company_id), request(world.carlos_partner))
            .await
            .unwrap();

        assert_eq!(
            response.labels.partner_name(world.carlos_partner),
            Some("Carlos Pereira")
        );
        assert_eq!(
            response.labels.partner_document(world.carlos_partner),
            Some("28625587887")
        );
    }

    #[tokio::test]
    async fn a_hire_dated_before_the_persons_later_record_is_invalid_on_admitted_on() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-01-31")), None).unwrap()
        });

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                RegisterEmployeeRequest {
                    admitted_on: Some(date("2020-01-01")),
                    ..request(world.jose.partner_id())
                },
            )
            .await;

        assert_eq!(invalid_field(result), "admitted_on");
    }

    #[tokio::test]
    async fn linking_an_account_even_his_own_requires_time_punch_update() {
        let world = World::new();
        let with_own = RegisterEmployeeRequest {
            user_id: Some(world.manager_user),
            ..request(world.carlos_partner)
        };

        let result = usecase(&world)
            .handle(
                &user(world.company_id, world.manager_user, &["employee:create"]),
                with_own,
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_answer_hides_the_document_and_phone_without_employee_read() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:create", "time_punch:update"]),
                RegisterEmployeeRequest {
                    user_id: Some(world.manager_user),
                    ..request(world.carlos_partner)
                },
            )
            .await
            .unwrap();

        let labels = &response.labels;
        assert_eq!(
            labels.partner_name(world.carlos_partner),
            Some("Carlos Pereira")
        );
        assert_eq!(labels.partner_document(world.carlos_partner), None);
        assert_eq!(labels.user_phone(world.manager_user), None);
        assert!(labels.user_is_member(world.manager_user));
    }
}
