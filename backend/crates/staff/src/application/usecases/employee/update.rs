use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{
    EmployeeLabels, PERSONAL_FIELDS, SalaryPorts, account_taken, check_account, check_account_free,
    check_cost_center, employee_exists, employee_json, punch_span,
};
use crate::application::ports::cost_center_directory::CostCenterDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::time_clock_limits::TimeClockLimits;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::usecases::salary::{
    access, check_category, first_set, months_with_payment, opened_by_admission,
    paid_reference_months, pending_is_a_conflict, salary_set_action,
};
use crate::application::usecases::{subjects, unique};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::salary_launch::SalaryLaunch;
use crate::enterprise::services::salary_ledger::{LedgerCommand, SalaryRaise};
use crate::enterprise::services::salary_raise::{
    PaidAtOldAmount, PaidSalary, PaymentOrigin, paid_at_old_amount,
};
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::employment_kind::EmploymentStatus;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::{
    Field, SalaryChange, SalaryTerms, TERMINATED_MESSAGE, admission_past_launch_message,
    first_due_month, proportional, worked_days,
};

pub struct UpdateEmployeeRequest {
    pub id: Uuid,
    pub job_title: Option<String>,
    pub admitted_on: Option<NaiveDate>,
    pub notes: Option<Option<String>>,
    pub user_id: Option<Option<Uuid>>,
    pub terminated_on: Option<Option<NaiveDate>>,
    pub salary: Field<i64>,
    pub pay_day: Field<i64>,
    pub salary_category_id: Field<Uuid>,
    /// The reference month a new `salary` amount applies from (#74 S3); the current month
    /// when absent. Read only when the amount changes on an employee that has terms.
    pub salary_starts_reference_month: Option<NaiveDate>,
    /// As in the register, when the salary is first set or the admission moves back.
    pub previous_month_paid: Option<bool>,
    pub expected_to_punch: Field<bool>,
    /// His sector, a payroll cost center; `Some(None)` leaves him without one.
    pub cost_center_id: Field<Uuid>,
    pub version: Option<i64>,
}

impl UpdateEmployeeRequest {
    #[cfg(test)]
    pub fn new(id: Uuid) -> Self {
        Self {
            id,
            job_title: None,
            admitted_on: None,
            notes: None,
            user_id: None,
            terminated_on: None,
            salary: None,
            pay_day: None,
            salary_category_id: None,
            salary_starts_reference_month: None,
            previous_month_paid: None,
            expected_to_punch: None,
            cost_center_id: None,
            version: None,
        }
    }
}

pub struct UpdateEmployeeResponse {
    pub data: Employee,
    pub labels: EmployeeLabels,
    /// Months requested by this change (the first salary, or a termination undone).
    pub launched: Vec<SalaryLaunch>,
    /// The reference months of the launched payables whose amount change was asked; `None`
    /// when the amount did not change (#74 S3).
    pub amount_changed_months: Option<Vec<Month>>,
    /// Months already paid for less than the new amount (AC-47); `None` when none qualifies.
    pub paid_at_old_amount: Option<PaidAtOldAmount>,
}

pub struct UpdateEmployeeUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
    salary: SalaryPorts,
    cost_centers: Option<Arc<dyn CostCenterDirectory>>,
    time_clock_limits: Option<Arc<dyn TimeClockLimits>>,
}

impl UpdateEmployeeUseCase {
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
            cost_centers: None,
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

    pub fn with_cost_centers(mut self, cost_centers: Arc<dyn CostCenterDirectory>) -> Self {
        self.cost_centers = Some(cost_centers);
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateEmployeeRequest,
    ) -> Result<UpdateEmployeeResponse, UseCaseError> {
        actor.require("employee:update")?;
        let change = SalaryChange {
            amount: request.salary,
            pay_day: request.pay_day,
            category_id: request.salary_category_id,
        };
        if !change.is_empty() {
            access::require_write(actor)?;
        }
        let now = self.salary.now();
        let today = date_of(now);

        let mut employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        if request
            .version
            .is_some_and(|version| version != employee.version())
        {
            return Err(RepositoryError::Conflict("staff.employees".to_string()).into());
        }
        let before = employee.clone();
        if let Some(job_title) = &request.job_title {
            employee.change_job_title(Some(job_title))?;
        }
        if let Some(notes) = &request.notes {
            employee.change_notes(notes.as_deref())?;
        }
        if let Some(expected) = request.expected_to_punch {
            employee.change_expected_to_punch(expected);
        }
        if let Some(cost_center_id) = request.cost_center_id {
            employee.change_cost_center(cost_center_id);
        }
        if let Some(cost_center_id) = employee
            .cost_center_id()
            .filter(|_| employee.cost_center_id() != before.cost_center_id())
        {
            check_cost_center(
                self.cost_centers.as_deref(),
                actor.company_id(),
                cost_center_id,
            )
            .await?;
        }
        if let Some(admitted_on) = request.admitted_on {
            employee.change_admission(admitted_on);
        }
        if let Some(terminated_on) = request.terminated_on {
            employee.change_termination(terminated_on);
        }
        if let Some(user_id) = request.user_id {
            employee.link(user_id);
            if employee.user_id() != before.user_id() {
                actor.require("time_punch:update")?;
            }
        }
        let before_terms = employee.salary().copied();
        access::require_schedule_change(
            actor,
            &access::ScheduleChange {
                has_salary: before_terms.is_some(),
                admission_changed: request
                    .admitted_on
                    .is_some_and(|day| day != before.admitted_on()),
                termination_reopened: request.terminated_on.is_some_and(|requested| {
                    access::reopens_termination(before.terminated_on(), requested)
                }),
            },
        )?;
        if !change.is_empty()
            && employee.kind().has_fixed_salary()
            && employee.status(today) == EmploymentStatus::Terminated
        {
            return Err(shared_kernel::DomainError::Invalid {
                field: "salary",
                message: TERMINATED_MESSAGE.to_string(),
            }
            .into());
        }
        employee.set_salary(SalaryTerms::apply(
            employee.kind(),
            before_terms.as_ref(),
            &change,
            false,
            Month::of(today),
        )?);
        let terms_changed = employee.salary().copied() != before_terms;
        let mut previous_month = None;
        if let Some(terms) = employee.salary().copied()
            && (before_terms.is_none() || employee.admitted_on() < before.admitted_on())
        {
            let first = if before_terms.is_none() {
                first_set(
                    self.salary.finance.as_ref(),
                    actor.company_id(),
                    Some(employee.partner_id()),
                    employee.admitted_on(),
                    terms,
                    today,
                    request.previous_month_paid,
                )
                .await?
            } else {
                let held: BTreeSet<Month> = self
                    .salary
                    .ledger
                    .held_months(actor.company_id(), employee.id())
                    .await?
                    .into_iter()
                    .collect();
                let stops = self
                    .salary
                    .ledger
                    .stops(actor.company_id(), employee.id())
                    .await?;
                opened_by_admission(
                    self.salary.finance.as_ref(),
                    &employee,
                    terms,
                    before.admitted_on(),
                    |month| held.contains(&month.due_month) || stops.covers(month.reference_month),
                    today,
                    request.previous_month_paid,
                )
                .await?
            }
            .answered(request.previous_month_paid)?;
            previous_month = first.previous_month;
            employee.set_salary(Some(first.terms));
        }
        if let Some(terms) = employee.salary()
            && employee.admitted_on() > before.admitted_on()
        {
            let first = first_due_month(terms.starts_month(), employee.admitted_on());
            let outside = self
                .salary
                .ledger
                .held_months(actor.company_id(), employee.id())
                .await?
                .into_iter()
                .filter(|month| *month >= terms.starts_month() && *month < first)
                .min();
            if let Some(month) = outside {
                return Err(shared_kernel::DomainError::Invalid {
                    field: "admitted_on",
                    message: admission_past_launch_message(month),
                }
                .into());
            }
        }
        let span = punch_span(self.time_punch_repository.as_ref(), &employee).await?;
        employee.check_dates(span)?;
        let same_person = self
            .employee_repository
            .of_partner(actor.company_id(), employee.partner_id())
            .await?;
        if employee.holds_uniqueness()
            && !before.holds_uniqueness()
            && same_person
                .iter()
                .any(|other| other.id() != employee.id() && other.holds_uniqueness())
        {
            return Err(employee_exists());
        }
        employee.check_overlap(&same_person)?;
        match employee.user_id() {
            Some(user_id) if employee.user_id() != before.user_id() => {
                check_account(
                    self.membership_directory.as_ref(),
                    self.employee_repository.as_ref(),
                    &employee,
                    user_id,
                )
                .await?;
            }
            _ => check_account_free(self.employee_repository.as_ref(), &employee).await?,
        }
        if let Some(terms) = employee.salary().filter(|_| terms_changed)
            && before_terms.is_none_or(|before| before.category_id() != terms.category_id())
        {
            check_category(
                self.salary.finance.as_ref(),
                actor.company_id(),
                terms.category_id(),
            )
            .await?;
        }

        let mut actions = vec![
            ActionPerformed::new(actor, "staff.employee.update", "employee", employee.id())
                .before(employee_json(&before))
                .after(employee_json(&employee))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids(unique(
                    subjects(&before).into_iter().chain(subjects(&employee)),
                )),
        ];
        if terms_changed || previous_month.is_some() {
            actions.push(salary_set_action(
                actor,
                before_terms.as_ref(),
                &employee,
                previous_month,
            ));
        }
        let paid = paid_reference_months(self.salary.finance.as_ref(), &employee, today).await?;
        let with_payment = months_with_payment(self.salary.finance.as_ref(), &employee).await?;
        // A new amount applies from a reference month (AC-46); what was already paid for it
        // is read once, before the transaction (E5-4).
        let raise = match (before_terms, employee.salary()) {
            (Some(before), Some(after)) if before.amount() != after.amount() => Some(raise_from(
                request.salary_starts_reference_month,
                before.amount(),
                today,
            )?),
            _ => None,
        };
        let paid_salaries = match raise {
            Some(raise) => self
                .salary
                .finance
                .salary_payments_since(
                    actor.company_id(),
                    employee.partner_id(),
                    raise.start.first_day(),
                )
                .await?
                .into_iter()
                .map(|payment| {
                    Ok(PaidSalary {
                        reference_month: Month::restore(payment.reference_month)?,
                        origin: if payment.origin == "scheduled_salary" {
                            PaymentOrigin::Scheduled
                        } else {
                            PaymentOrigin::Manual
                        },
                        amount: payment.amount,
                        has_settlement: payment.has_settlement,
                    })
                })
                .collect::<Result<Vec<_>, shared_kernel::DomainError>>()?,
            None => Vec::new(),
        };
        let effects = self
            .salary
            .ledger
            .save(
                &employee,
                &actions,
                &LedgerCommand::Reconcile {
                    today,
                    retry_rejected: terms_changed,
                    paid,
                    with_payment,
                    raise,
                },
                actor,
                now,
            )
            .await
            .map_err(pending_is_a_conflict)
            .map_err(account_taken)?;
        employee.mark_saved();
        if let Some(limits) = &self.time_clock_limits {
            limits.linked(actor.company_id(), employee.id(), employee.user_id());
        }
        let paid_at_old_amount = raise.zip(employee.salary()).and_then(|(raise, terms)| {
            paid_at_old_amount(&paid_salaries, raise.start, |month| {
                let launched = effects.days_to_pay.get(&month).copied();
                launched
                    .unwrap_or_else(|| {
                        Some(worked_days(
                            month,
                            employee.admitted_on(),
                            employee.terminated_on(),
                        ))
                    })
                    .map_or(terms.amount(), |days| {
                        proportional(terms.amount(), month, days)
                    })
            })
        });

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
        Ok(UpdateEmployeeResponse {
            data: employee,
            labels,
            launched: effects.launched(),
            amount_changed_months: raise.map(|_| effects.amount_changed_months),
            paid_at_old_amount,
        })
    }
}

/// The reference month a raise applies from: the current month when absent, any month
/// before it, at most the next one (AC-46).
fn raise_from(
    requested: Option<NaiveDate>,
    previous_amount: i64,
    today: NaiveDate,
) -> Result<SalaryRaise, UseCaseError> {
    let current = Month::of(today);
    let start = match requested {
        None => current,
        Some(day) => {
            let month = Month::restore(day).map_err(|_| shared_kernel::DomainError::Invalid {
                field: "salary_starts_reference_month",
                message: "Informe o primeiro dia do mês de referência.".to_string(),
            })?;
            if month > current.next() {
                return Err(shared_kernel::DomainError::Invalid {
                    field: "salary_starts_reference_month",
                    message:
                        "A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês."
                            .to_string(),
                }
                .into());
            }
            month
        }
    };
    Ok(SalaryRaise {
        start,
        previous_amount,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::cost_center_directory::FakeCostCenterDirectory;
    use crate::application::usecases::fixtures::{
        FULL_WEEK, World, at, conflict_code, date, invalid_field, member, owner, rule_code, user,
    };

    fn usecase(world: &World) -> UpdateEmployeeUseCase {
        UpdateEmployeeUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            world.salary_ports_now(),
        )
    }

    #[tokio::test]
    async fn sets_and_clears_the_sector_checking_only_a_new_one() {
        let world = World::new();
        let sector = Uuid::now_v7();
        let actor = member(world.company_id, &["employee:update"]);
        let change = |cost_center_id| UpdateEmployeeRequest {
            cost_center_id: Some(cost_center_id),
            ..UpdateEmployeeRequest::new(world.jose.id())
        };
        let known = usecase(&world).with_cost_centers(Arc::new(FakeCostCenterDirectory(vec![(
            world.company_id,
            sector,
        )])));

        let set = known.handle(&actor, change(Some(sector))).await.unwrap();
        let unknown = known.handle(&actor, change(Some(Uuid::now_v7()))).await;
        let kept_after_its_removal = usecase(&world)
            .handle(&actor, change(Some(sector)))
            .await
            .unwrap();
        let cleared = usecase(&world).handle(&actor, change(None)).await.unwrap();

        assert_eq!(set.data.cost_center_id(), Some(sector));
        assert!(matches!(
            unknown.err(),
            Some(UseCaseError::NotFound("cost_center"))
        ));
        assert_eq!(kept_after_its_removal.data.cost_center_id(), Some(sector));
        assert_eq!(cleared.data.cost_center_id(), None);
    }

    #[tokio::test]
    async fn changes_the_job_title_notes_and_admission() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:update"]),
                UpdateEmployeeRequest {
                    job_title: Some(" Encarregado ".to_string()),
                    notes: Some(Some("Turno da noite".to_string())),
                    admitted_on: Some(date("2024-02-01")),
                    version: Some(1),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.job_title(), "Encarregado");
        assert_eq!(response.data.notes(), Some("Turno da noite"));
        assert_eq!(response.data.version(), 2);
        let stored = world.store.employee(world.jose.id()).unwrap();
        assert_eq!(stored.admitted_on(), date("2024-02-01"));
        assert_eq!(stored.version(), 2);
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.employee.update");
        assert!(action.before.is_some());
    }

    #[tokio::test]
    async fn another_version_is_a_conflict() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    UpdateEmployeeRequest {
                        job_title: Some("Encarregado".to_string()),
                        version: Some(7),
                        ..UpdateEmployeeRequest::new(world.jose.id())
                    }
                )
                .await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
    }

    #[tokio::test]
    async fn the_admission_is_not_after_the_first_valid_punch() {
        let world = World::new();
        world.punch(&world.jose, at(date("2024-03-04"), "07:58"));

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        UpdateEmployeeRequest {
                            admitted_on: Some(date("2024-03-05")),
                            ..UpdateEmployeeRequest::new(world.jose.id())
                        }
                    )
                    .await
            ),
            "admitted_on"
        );
    }

    #[tokio::test]
    async fn links_and_unlinks_an_account_and_audits_both_users() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let linked = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    user_id: Some(Some(world.manager_user)),
                    ..UpdateEmployeeRequest::new(world.maria.id())
                },
            )
            .await
            .unwrap();
        let unlinked = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    user_id: Some(None),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(linked.data.user_id(), Some(world.manager_user));
        assert_eq!(unlinked.data.user_id(), None);
        let unlink = &world.store.actions()[1];
        assert!(unlink.subject_ids.contains(&world.jose_user));
        assert!(unlink.subject_ids.contains(&world.jose.partner_id()));
    }

    #[tokio::test]
    async fn an_account_not_a_member_or_in_use_is_refused() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);
        let link = |user_id: Uuid| UpdateEmployeeRequest {
            user_id: Some(Some(user_id)),
            ..UpdateEmployeeRequest::new(world.maria.id())
        };

        assert_eq!(
            rule_code(usecase.handle(&actor, link(world.outsider_user)).await),
            "not_a_member"
        );
        assert_eq!(
            conflict_code(usecase.handle(&actor, link(world.antonio_user)).await),
            "employee_account_in_use"
        );
    }

    #[tokio::test]
    async fn sets_or_undoes_a_termination() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let terminated = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    terminated_on: Some(Some(date("2025-01-31"))),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await
            .unwrap();
        let undone = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    terminated_on: Some(None),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(terminated.data.terminated_on(), Some(date("2025-01-31")));
        assert_eq!(undone.data.terminated_on(), None);
    }

    #[tokio::test]
    async fn a_date_that_changes_a_closed_month_is_refused_and_only_then() {
        let world = World::new();
        world.schedule(&world.jose, "2025-01-01", FULL_WEEK);
        world.close_month(&world.jose, "2025-02");
        let usecase = usecase(&world);
        let actor = owner(world.company_id);
        let admitted = |day: &str| UpdateEmployeeRequest {
            admitted_on: Some(date(day)),
            ..UpdateEmployeeRequest::new(world.jose.id())
        };
        let last_day = |day: Option<&str>| UpdateEmployeeRequest {
            terminated_on: Some(day.map(date)),
            ..UpdateEmployeeRequest::new(world.jose.id())
        };

        for request in [admitted("2025-02-04"), last_day(Some("2025-02-20"))] {
            let refused = usecase.handle(&actor, request).await;

            assert_eq!(rule_code(refused), "month_closed");
        }
        assert_eq!(
            world.store.employee(world.jose.id()),
            Some(world.jose.clone())
        );
        for request in [
            admitted("2025-01-20"),
            last_day(Some("2025-02-28")),
            last_day(None),
        ] {
            assert!(usecase.handle(&actor, request).await.is_ok());
        }

        world.store.update_employee(world.jose.id(), |jose| {
            jose.change_termination(Some(date("2025-02-20")));
        });
        let undone = usecase.handle(&actor, last_day(None)).await;
        assert_eq!(rule_code(undone), "month_closed");
    }

    #[tokio::test]
    async fn undoing_a_termination_keeps_one_active_employee_per_person_and_account() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-01-31")), None).unwrap()
        });
        let rehired = Employee::new(crate::enterprise::entities::employee::NewEmployee {
            company_id: world.company_id,
            partner_id: world.jose.partner_id(),
            kind: Some("registered"),
            user_id: None,
            job_title: Some("Operador"),
            admitted_on: Some(date("2025-03-01")),
            notes: None,
        })
        .unwrap();
        world.store.add_employee(rehired);

        assert_eq!(
            conflict_code(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        UpdateEmployeeRequest {
                            terminated_on: Some(None),
                            ..UpdateEmployeeRequest::new(world.jose.id())
                        }
                    )
                    .await
            ),
            "employee_exists"
        );
    }

    fn rehire(world: &World, admitted_on: &str, terminated_on: Option<&str>) -> Employee {
        let mut rehired = Employee::new(crate::enterprise::entities::employee::NewEmployee {
            company_id: world.company_id,
            partner_id: world.jose.partner_id(),
            kind: Some("registered"),
            user_id: None,
            job_title: Some("Operador"),
            admitted_on: Some(date(admitted_on)),
            notes: None,
        })
        .unwrap();
        if let Some(last_day) = terminated_on {
            rehired.terminate(Some(date(last_day)), None).unwrap();
        }
        world.store.add_employee(rehired.clone());
        rehired
    }

    #[tokio::test]
    async fn the_records_of_one_person_never_overlap() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-01-31")), None).unwrap()
        });
        let later = rehire(&world, "2025-03-01", Some("2025-06-30"));
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let undone = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    terminated_on: Some(None),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await;
        let past_the_next = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    terminated_on: Some(Some(date("2025-03-01"))),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await;
        let moved_back = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    admitted_on: Some(date("2025-01-31")),
                    ..UpdateEmployeeRequest::new(later.id())
                },
            )
            .await;
        let still_apart = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    terminated_on: Some(Some(date("2025-02-28"))),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await;

        match undone {
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field, message })) => {
                assert_eq!(field, "terminated_on");
                assert_eq!(
                    message,
                    "O desligamento não pode passar da admissão do vínculo seguinte desta pessoa."
                );
            }
            _ => panic!("expected an overlap on terminated_on"),
        }
        assert_eq!(invalid_field(past_the_next), "terminated_on");
        assert_eq!(invalid_field(moved_back), "admitted_on");
        assert!(still_apart.is_ok());
    }

    #[tokio::test]
    async fn a_termination_before_the_last_valid_punch_is_invalid() {
        let world = World::new();
        world.punch(&world.jose, at(date("2025-02-03"), "07:58"));

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        UpdateEmployeeRequest {
                            terminated_on: Some(Some(date("2025-02-02"))),
                            ..UpdateEmployeeRequest::new(world.jose.id())
                        }
                    )
                    .await
            ),
            "terminated_on"
        );
    }

    #[tokio::test]
    async fn requires_employee_update_and_an_employee_of_the_company() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.jose_actor(),
                    UpdateEmployeeRequest::new(world.jose.id())
                )
                .await,
            Err(UseCaseError::Forbidden("employee:update"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(Uuid::now_v7()),
                    UpdateEmployeeRequest::new(world.jose.id())
                )
                .await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }

    #[tokio::test]
    async fn the_audit_keeps_both_states_and_clears_notes_with_null() {
        let world = World::new();
        usecase(&world)
            .handle(
                &owner(world.company_id),
                UpdateEmployeeRequest {
                    notes: Some(Some("Turno da noite".to_string())),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await
            .unwrap();

        let cleared = usecase(&world)
            .handle(
                &owner(world.company_id),
                UpdateEmployeeRequest {
                    notes: Some(None),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(cleared.data.notes(), None);
        let action = &world.store.actions()[1];
        assert_eq!(action.before.as_ref().unwrap()["notes"], "Turno da noite");
        assert!(action.after.as_ref().unwrap()["notes"].is_null());
        assert_eq!(action.personal_fields, ["/job_title", "/notes"]);
    }

    #[tokio::test]
    async fn an_empty_job_title_or_a_long_note_is_invalid_on_its_field() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let job_title = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    job_title: Some("  ".to_string()),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await;
        let notes = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    notes: Some(Some("x".repeat(10_001))),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await;

        assert_eq!(invalid_field(job_title), "job_title");
        assert_eq!(invalid_field(notes), "notes");
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_removed_employee_is_not_found() {
        let world = World::new();
        world
            .store
            .update_employee(world.maria.id(), |maria| maria.remove());

        let result = usecase(&world)
            .handle(
                &owner(world.company_id),
                UpdateEmployeeRequest::new(world.maria.id()),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("employee"))));
    }

    #[tokio::test]
    async fn a_member_with_only_the_read_permission_cannot_update() {
        let world = World::new();

        let result = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:read", "employee:create"]),
                UpdateEmployeeRequest::new(world.jose.id()),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("employee:update"))
        ));
    }

    #[tokio::test]
    async fn linking_or_unlinking_an_account_requires_time_punch_update() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = user(world.company_id, world.manager_user, &["employee:update"]);

        let own = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    user_id: Some(Some(world.manager_user)),
                    ..UpdateEmployeeRequest::new(world.maria.id())
                },
            )
            .await;
        let unlink = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    user_id: Some(None),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await;
        let same = usecase
            .handle(
                &actor,
                UpdateEmployeeRequest {
                    user_id: Some(Some(world.jose_user)),
                    job_title: Some("Encarregado".to_string()),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await
            .unwrap();

        assert!(matches!(
            own,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert!(matches!(
            unlink,
            Err(UseCaseError::Forbidden("time_punch:update"))
        ));
        assert_eq!(same.data.user_id(), Some(world.jose_user));
        assert_eq!(world.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn the_answer_hides_the_document_and_phone_without_employee_read() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:update"]),
                UpdateEmployeeRequest {
                    job_title: Some("Encarregado".to_string()),
                    ..UpdateEmployeeRequest::new(world.jose.id())
                },
            )
            .await
            .unwrap();
        let shown = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:update", "employee:read"]),
                UpdateEmployeeRequest::new(world.jose.id()),
            )
            .await
            .unwrap();

        assert_eq!(
            response.labels.partner_document(world.jose.partner_id()),
            None
        );
        assert_eq!(response.labels.user_phone(world.jose_user), None);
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
