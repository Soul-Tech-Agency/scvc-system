use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{EmployeeLabels, PERSONAL_FIELDS, SalaryPorts, employee_json, punch_span};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::salary_ledger_repository::LedgerWrite;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::usecases::salary::{
    access, check_category, first_set, months_with_payment, paid_reference_months,
    pending_is_a_conflict, salary_set_action,
};
use crate::application::usecases::{rule, subjects};
use crate::enterprise::entities::employee::{Employee, NewEmployee};
use crate::enterprise::entities::salary_launch::SalaryLaunch;
use crate::enterprise::services::salary_ledger::LedgerCommand;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::employment_kind::EmploymentKind;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::{SalaryChange, SalaryTerms, reference_month_for};

const SAME_KIND: &str = "Escolha um tipo diferente do atual.";
const DATE_REQUIRED: &str = "Informe a partir de quando vale o novo tipo.";
const FIRST_DAY_ONLY: &str = "Quem já tem salário muda de tipo no dia 1º do mês atual ou de um mês seguinte, para o mês não ser pago duas vezes.";
const ALREADY_ENDED: &str =
    "Este funcionário já tem data de desligamento. Desfaça o desligamento para mudar o tipo.";

pub struct ChangeEmployeeKindRequest {
    pub id: Uuid,
    pub kind: Option<String>,
    /// The first day in the new kind; the current record ends the day before.
    pub starts_on: Option<NaiveDate>,
    /// As in the register, for the new kind.
    pub salary: Option<i64>,
    pub pay_day: Option<i64>,
    pub salary_category_id: Option<Uuid>,
    pub previous_month_paid: Option<bool>,
}

pub struct ChangeEmployeeKindResponse {
    /// The new record.
    pub data: Employee,
    pub labels: EmployeeLabels,
    pub launched: Vec<SalaryLaunch>,
    /// The months of the ended record whose withdrawal started.
    pub withdrawn_months: Vec<Month>,
}

/// Ends the employee's record the day before `starts_on` and opens another of the new kind, for
/// the same person and account, in one transaction (FOL F11, FOL-01, user 2026-12-29). The
/// punches, the sheets and the launched months stay with the record they were made in.
pub struct ChangeEmployeeKindUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
    salary: SalaryPorts,
}

fn invalid(field: &'static str, message: String) -> UseCaseError {
    DomainError::Invalid { field, message }.into()
}

impl ChangeEmployeeKindUseCase {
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
        request: ChangeEmployeeKindRequest,
    ) -> Result<ChangeEmployeeKindResponse, UseCaseError> {
        actor.require("employee:update")?;
        actor.require("employee:create")?;
        let new_kind = request
            .kind
            .as_deref()
            .map(str::trim)
            .and_then(|kind| EmploymentKind::parse(kind).ok());
        if new_kind.is_some_and(EmploymentKind::has_fixed_salary) {
            access::require_write(actor)?;
        }

        let company_id = actor.company_id();
        let current = self
            .employee_repository
            .find_by_id(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        if new_kind == Some(current.kind()) {
            return Err(invalid("kind", SAME_KIND.to_string()));
        }
        if current.terminated_on().is_some() {
            return Err(rule("employee_already_ended", ALREADY_ENDED));
        }
        let now = self.salary.now();
        let today = date_of(now);
        let starts_on = request
            .starts_on
            .ok_or_else(|| invalid("starts_on", DATE_REQUIRED.to_string()))?;
        let mut started = Employee::new(NewEmployee {
            company_id,
            partner_id: current.partner_id(),
            kind: request.kind.as_deref(),
            user_id: current.user_id(),
            job_title: Some(current.job_title()),
            admitted_on: Some(starts_on),
            notes: current.notes(),
        })?;
        started.change_expected_to_punch(current.expected_to_punch());
        if started.kind() != EmploymentKind::DayLaborer {
            started.change_cost_center(current.cost_center_id());
        }
        started.set_salary(SalaryTerms::apply(
            started.kind(),
            None,
            &SalaryChange {
                amount: request.salary.map(Some),
                pay_day: request.pay_day.map(Some),
                category_id: request.salary_category_id.map(Some),
            },
            true,
            Month::of(today),
        )?);
        let ended = self.ended(&current, starts_on, today).await?;
        let with_payment = months_with_payment(self.salary.finance.as_ref(), &ended).await?;
        let freed = self.freed_months(&ended, starts_on, &with_payment).await?;

        let mut previous_month = None;
        if let Some(terms) = started.salary().copied() {
            let first = first_set(
                self.salary.finance.as_ref(),
                company_id,
                Some(started.partner_id()),
                starts_on,
                terms,
                today,
                request.previous_month_paid,
            )
            .await?
            .answered(request.previous_month_paid)?;
            previous_month = first.previous_month;
            started.set_salary(Some(first.terms));
            check_category(
                self.salary.finance.as_ref(),
                company_id,
                terms.category_id(),
            )
            .await?;
        }

        let mut after = employee_json(&ended);
        after["new_employee_id"] = json!(started.id());
        after["new_kind"] = json!(started.kind().as_str());
        let ended_actions =
            [
                ActionPerformed::new(actor, "staff.employee.change_kind", "employee", ended.id())
                    .before(employee_json(&current))
                    .after(after)
                    .personal_fields(PERSONAL_FIELDS)
                    .subject_ids(subjects(&ended)),
            ];
        let mut started_actions = vec![
            ActionPerformed::new(actor, "staff.employee.register", "employee", started.id())
                .after(employee_json(&started))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids(subjects(&started)),
        ];
        if started.salary().is_some() {
            started_actions.push(salary_set_action(actor, None, &started, previous_month));
        }
        let paid_of_ended =
            paid_reference_months(self.salary.finance.as_ref(), &ended, today).await?;
        let mut paid_of_started =
            paid_reference_months(self.salary.finance.as_ref(), &started, today).await?;
        paid_of_started.retain(|month| !freed.contains(month));
        let reconcile = |paid, with_payment| LedgerCommand::Reconcile {
            today,
            retry_rejected: false,
            paid,
            with_payment,
            raise: None,
        };
        let (withdrawn, launched) = self
            .salary
            .ledger
            .change_kind(
                LedgerWrite {
                    employee: &ended,
                    actions: &ended_actions,
                    command: &reconcile(paid_of_ended, with_payment),
                },
                LedgerWrite {
                    employee: &started,
                    actions: &started_actions,
                    command: &reconcile(paid_of_started, BTreeSet::new()),
                },
                actor,
                now,
            )
            .await
            .map_err(pending_is_a_conflict)?;

        let labels = EmployeeLabels::load(
            self.employee_repository.as_ref(),
            self.partner_directory.as_ref(),
            self.membership_directory.as_ref(),
            company_id,
            &[&started],
            today,
        )
        .await?
        .for_actor(actor)
        .with_salary(self.salary.finance.as_ref(), actor, &[&started])
        .await?;
        Ok(ChangeEmployeeKindResponse {
            data: started,
            labels,
            launched: launched.launched(),
            withdrawn_months: withdrawn.withdrawn_months,
        })
    }

    /// The current record ending the day before `starts_on`. One with a salary only changes at
    /// the turn of a month that isn't past: no month has two salaries of the same person.
    async fn ended(
        &self,
        current: &Employee,
        starts_on: NaiveDate,
        today: NaiveDate,
    ) -> Result<Employee, UseCaseError> {
        let month = Month::of(starts_on);
        if current.salary().is_some()
            && (starts_on != month.first_day() || month < Month::of(today))
        {
            return Err(invalid("starts_on", FIRST_DAY_ONLY.to_string()));
        }
        let span = punch_span(self.time_punch_repository.as_ref(), current).await?;
        if let Some(span) = span.filter(|span| starts_on <= span.last) {
            return Err(invalid(
                "starts_on",
                format!(
                    "Há ponto registrado em {}. O novo tipo só pode começar depois desse dia.",
                    span.last.format("%d/%m/%Y")
                ),
            ));
        }
        let last_day = starts_on
            .pred_opt()
            .filter(|last_day| *last_day >= current.admitted_on())
            .ok_or_else(|| {
                invalid(
                    "starts_on",
                    format!(
                        "O novo tipo precisa começar depois de {}, o primeiro dia no tipo atual.",
                        current.admitted_on().format("%d/%m/%Y")
                    ),
                )
            })?;
        let mut ended = current.clone();
        ended.terminate(Some(last_day), span)?;
        Ok(ended)
    }

    /// The reference months from `starts_on` on that the ended record holds, which this change
    /// withdraws. One with a payment can't be, so it refuses.
    async fn freed_months(
        &self,
        ended: &Employee,
        starts_on: NaiveDate,
        with_payment: &BTreeSet<Month>,
    ) -> Result<BTreeSet<Month>, UseCaseError> {
        let freed: BTreeSet<Month> = self
            .salary
            .ledger
            .held_months(ended.company_id(), ended.id())
            .await?
            .into_iter()
            .map(reference_month_for)
            .filter(|month| *month >= Month::of(starts_on))
            .collect();
        let paid = freed.intersection(with_payment).max().copied();
        match paid {
            Some(month) => Err(invalid(
                "starts_on",
                format!(
                    "O salário de {} já tem pagamento. Escolha um mês depois dele, ou estorne o pagamento antes.",
                    month.first_day().format("%m/%Y")
                ),
            )),
            None => Ok(freed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::cost_center_directory::FakeCostCenterDirectory;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::finance_directory::DirectoryPaidSalary;
    use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
    use crate::application::usecases::employee::register::{
        RegisterEmployeeRequest, RegisterEmployeeUseCase,
    };
    use crate::application::usecases::fixtures::{
        FULL_WEEK, World, at, clock_on, date, invalid_field, member, owner, rule_code,
    };
    use crate::enterprise::entities::salary_launch::SalaryLaunchStatus::{
        self, Rejected, Requested,
    };

    fn usecase(
        world: &World,
        day: &str,
        finance: FakeFinanceDirectory,
    ) -> ChangeEmployeeKindUseCase {
        ChangeEmployeeKindUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            SalaryPorts {
                ledger: world.store.clone(),
                finance: Arc::new(finance),
                clock: clock_on(day),
            },
        )
    }

    fn to_registered(world: &World, id: Uuid, starts_on: &str) -> ChangeEmployeeKindRequest {
        ChangeEmployeeKindRequest {
            id,
            kind: Some("registered".to_string()),
            starts_on: Some(date(starts_on)),
            salary: Some(300_000),
            pay_day: None,
            salary_category_id: Some(world.salary_category),
            previous_month_paid: None,
        }
    }

    fn to_contractor(world: &World, id: Uuid, starts_on: &str) -> ChangeEmployeeKindRequest {
        ChangeEmployeeKindRequest {
            kind: Some("contractor".to_string()),
            pay_day: Some(10),
            ..to_registered(world, id, starts_on)
        }
    }

    fn to_day_laborer(id: Uuid, starts_on: &str) -> ChangeEmployeeKindRequest {
        ChangeEmployeeKindRequest {
            id,
            kind: Some("day_laborer".to_string()),
            starts_on: Some(date(starts_on)),
            salary: None,
            pay_day: None,
            salary_category_id: None,
            previous_month_paid: None,
        }
    }

    /// Carlos, Registrado since 2024 with a salary set on 04/11/2026: November and December
    /// requested.
    async fn carlos(world: &World) -> Employee {
        carlos_of(world, None).await
    }

    async fn carlos_of(world: &World, sector: Option<Uuid>) -> Employee {
        RegisterEmployeeUseCase::new(
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            world.salary_ports("2026-11-04"),
        )
        .with_cost_centers(Arc::new(FakeCostCenterDirectory(
            sector
                .map(|sector| (world.company_id, sector))
                .into_iter()
                .collect(),
        )))
        .handle(
            &owner(world.company_id),
            RegisterEmployeeRequest {
                partner_id: world.carlos_partner,
                kind: Some("registered".to_string()),
                user_id: None,
                job_title: Some("Operador".to_string()),
                admitted_on: Some(date("2024-03-01")),
                notes: None,
                salary: Some(250_000),
                pay_day: None,
                salary_category_id: Some(world.salary_category),
                previous_month_paid: None,
                expected_to_punch: None,
                cost_center_id: sector,
            },
        )
        .await
        .unwrap()
        .data
    }

    fn message<T>(result: Result<T, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { message, .. })) => message,
            Err(other) => panic!("expected an invalid field, got {other:?}"),
            Ok(_) => panic!("expected an invalid field"),
        }
    }

    #[tokio::test]
    async fn a_day_laborer_becomes_registered_with_the_first_month_proportional() {
        let world = World::new();

        let response = usecase(&world, "2026-11-20", world.finance())
            .handle(
                &owner(world.company_id),
                to_registered(&world, world.antonio.id(), "2026-11-20"),
            )
            .await
            .unwrap();

        let ended = world.store.employee(world.antonio.id()).unwrap();
        assert_eq!(ended.terminated_on(), Some(date("2026-11-19")));
        assert_eq!(ended.kind(), EmploymentKind::DayLaborer);
        let started = response.data;
        assert_eq!(started.kind(), EmploymentKind::Registered);
        assert_eq!(started.admitted_on(), date("2026-11-20"));
        assert_eq!(started.partner_id(), world.antonio.partner_id());
        assert_eq!(started.user_id(), Some(world.antonio_user));
        assert_eq!(started.job_title(), world.antonio.job_title());
        let launched: Vec<(String, i64)> = response
            .launched
            .iter()
            .map(|launch| (launch.reference_month().label(), launch.amount()))
            .collect();
        assert_eq!(
            launched,
            [
                ("2026-11".to_string(), 110_000),
                ("2026-12".to_string(), 300_000)
            ]
        );
    }

    #[tokio::test]
    async fn the_sector_goes_along_except_to_a_day_laborer() {
        let sector = Some(Uuid::now_v7());
        for (day_laborer, expected) in [(false, sector), (true, None)] {
            let world = World::new();
            let carlos = carlos_of(&world, sector).await;
            let request = if day_laborer {
                to_day_laborer(carlos.id(), "2026-12-01")
            } else {
                to_contractor(&world, carlos.id(), "2026-12-01")
            };

            let response = usecase(&world, "2026-12-05", world.finance())
                .handle(&owner(world.company_id), request)
                .await
                .unwrap();

            assert_eq!(response.data.cost_center_id(), expected);
        }
    }

    #[tokio::test]
    async fn the_choice_of_the_day_list_goes_along_and_an_empty_one_follows_the_new_kind() {
        for choice in [None, Some(true), Some(false)] {
            let world = World::new();
            world.store.update_employee(world.antonio.id(), |antonio| {
                antonio.change_expected_to_punch(choice);
            });

            let started = usecase(&world, "2026-11-20", world.finance())
                .handle(
                    &owner(world.company_id),
                    to_registered(&world, world.antonio.id(), "2026-11-20"),
                )
                .await
                .unwrap()
                .data;

            assert_eq!(started.expected_to_punch(), choice);
            assert_eq!(started.shows_without_punches(), choice.unwrap_or(true));
        }
    }

    #[tokio::test]
    async fn the_access_is_never_ended_by_a_change_already_in_effect() {
        let world = World::new();

        usecase(&world, "2026-11-20", world.finance())
            .handle(
                &owner(world.company_id),
                to_registered(&world, world.antonio.id(), "2026-11-10"),
            )
            .await
            .unwrap();

        assert!(world.store.events_of("EmployeeTerminated").is_empty());
    }

    #[tokio::test]
    async fn the_change_is_audited_on_both_records_without_the_salary() {
        let world = World::new();

        let started = usecase(&world, "2026-11-20", world.finance())
            .handle(
                &owner(world.company_id),
                to_registered(&world, world.antonio.id(), "2026-11-20"),
            )
            .await
            .unwrap()
            .data;

        let actions = world.store.actions();
        let change = actions
            .iter()
            .find(|action| action.action == "staff.employee.change_kind")
            .unwrap();
        assert_eq!(change.entity_id, world.antonio.id());
        let after = change.after.as_ref().unwrap();
        assert_eq!(after["terminated_on"], "2026-11-19");
        assert_eq!(after["new_employee_id"], json!(started.id()));
        assert_eq!(after["new_kind"], "registered");
        assert!(after.get("salary").is_none());
        for action in ["staff.employee.register", "staff.employee.salary_set"] {
            assert!(
                actions
                    .iter()
                    .any(|stored| stored.action == action && stored.entity_id == started.id())
            );
        }
    }

    #[tokio::test]
    async fn a_registered_with_a_salary_becomes_a_contractor_at_the_turn_of_the_month() {
        let world = World::new();
        let carlos = carlos(&world).await;
        let finance =
            world
                .finance()
                .salary_paid(world.company_id, world.carlos_partner, date("2026-11-01"));

        let response = usecase(&world, "2026-11-20", finance)
            .handle(
                &owner(world.company_id),
                to_contractor(&world, carlos.id(), "2026-12-01"),
            )
            .await
            .unwrap();

        assert!(response.withdrawn_months.is_empty());
        let of = |employee: Uuid| -> Vec<String> {
            world
                .store
                .launches()
                .iter()
                .filter(|launch| launch.employee_id() == employee && launch.status() == Requested)
                .map(|launch| launch.reference_month().label())
                .collect()
        };
        assert_eq!(of(carlos.id()), ["2026-10", "2026-11"]);
        assert_eq!(of(response.data.id()), ["2026-12"]);
    }

    #[tokio::test]
    async fn the_months_launched_in_the_old_kind_are_withdrawn_and_launched_in_the_new_one() {
        let world = World::new();
        let carlos = carlos(&world).await;
        let finance =
            world
                .finance()
                .salary_paid(world.company_id, world.carlos_partner, date("2026-11-01"));

        let response = usecase(&world, "2026-11-20", finance)
            .handle(
                &owner(world.company_id),
                to_contractor(&world, carlos.id(), "2026-11-01"),
            )
            .await
            .unwrap();

        let november: Vec<(Uuid, bool)> = world
            .store
            .launches()
            .iter()
            .filter(|launch| launch.reference_month().label() == "2026-11")
            .map(|launch| (launch.employee_id(), launch.awaits_withdrawal()))
            .collect();
        assert_eq!(november, [(carlos.id(), true), (response.data.id(), false)]);
    }

    #[tokio::test]
    async fn a_month_waiting_for_a_reopen_stays_with_the_old_record_and_is_launched_once() {
        let world = World::new();
        let carlos = carlos(&world).await;
        let waiting = world
            .store
            .launches()
            .iter()
            .find(|launch| launch.reference_month().label() == "2026-11")
            .unwrap()
            .id();
        world.store.update_launch(waiting, |row| {
            row.rejected("period_closed", at(date("2026-12-02"), "08:00"));
        });
        let owners = |month: &str| -> Vec<(Uuid, SalaryLaunchStatus)> {
            world
                .store
                .launches()
                .iter()
                .filter(|launch| launch.reference_month().label() == month)
                .filter(|launch| !launch.awaits_withdrawal())
                .map(|launch| (launch.employee_id(), launch.status()))
                .collect()
        };

        let contractor = usecase(&world, "2026-12-05", world.finance())
            .handle(
                &owner(world.company_id),
                to_contractor(&world, carlos.id(), "2026-12-01"),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(owners("2026-11"), [(carlos.id(), Rejected)]);
        assert_eq!(owners("2026-12"), [(contractor.id(), Requested)]);

        for employee_id in [carlos.id(), contractor.id()] {
            world
                .store
                .apply(
                    world.company_id,
                    employee_id,
                    &LedgerCommand::Job {
                        today: date("2026-12-06"),
                        paid: BTreeSet::new(),
                        settled: BTreeSet::new(),
                    },
                    &owner(world.company_id),
                    at(date("2026-12-06"), "08:00"),
                )
                .await
                .unwrap();
        }

        assert_eq!(owners("2026-11"), [(carlos.id(), Requested)]);
        assert_eq!(owners("2026-12"), [(contractor.id(), Requested)]);
    }

    #[tokio::test]
    async fn a_month_already_paid_in_the_old_kind_refuses_the_change() {
        let world = World::new();
        let carlos = carlos(&world).await;
        let finance = world.finance().salary_payment(
            world.company_id,
            world.carlos_partner,
            DirectoryPaidSalary {
                reference_month: date("2026-11-01"),
                origin: "scheduled_salary".to_string(),
                amount: 250_000,
                has_settlement: true,
            },
        );

        let result = usecase(&world, "2026-11-20", finance)
            .handle(
                &owner(world.company_id),
                to_day_laborer(carlos.id(), "2026-11-01"),
            )
            .await;

        assert_eq!(
            message(result),
            "O salário de 11/2026 já tem pagamento. Escolha um mês depois dele, ou estorne o pagamento antes."
        );
        assert_eq!(
            world.store.employee(carlos.id()).unwrap().terminated_on(),
            None
        );
    }

    #[tokio::test]
    async fn who_has_a_salary_changes_only_on_the_first_day_of_a_month_not_past() {
        let world = World::new();
        let carlos = carlos(&world).await;

        for starts_on in ["2026-11-15", "2026-10-01", "2026-12-02"] {
            let result = usecase(&world, "2026-11-20", world.finance())
                .handle(
                    &owner(world.company_id),
                    to_day_laborer(carlos.id(), starts_on),
                )
                .await;

            assert_eq!(message(result), FIRST_DAY_ONLY, "{starts_on}");
        }
    }

    #[tokio::test]
    async fn a_start_that_changes_a_closed_month_of_the_old_record_is_refused() {
        let world = World::new();
        world.schedule(&world.jose, "2026-09-01", FULL_WEEK);
        world.close_month(&world.jose, "2026-09");
        let usecase = usecase(&world, "2026-11-20", world.finance());
        let actor = owner(world.company_id);
        let on = |starts_on: &str| to_day_laborer(world.jose.id(), starts_on);

        let refused = usecase.handle(&actor, on("2026-09-30")).await;

        assert_eq!(rule_code(refused), "month_closed");
        assert_eq!(world.store.employees().len(), 3);
        assert!(usecase.handle(&actor, on("2026-10-01")).await.is_ok());
    }

    #[tokio::test]
    async fn a_date_up_to_the_last_punch_is_refused_and_the_message_says_the_day() {
        let world = World::new();
        world.punch(&world.antonio, at(date("2026-11-18"), "07:00"));

        for (starts_on, refused) in [("2026-11-18", true), ("2026-11-19", false)] {
            let result = usecase(&world, "2026-11-20", world.finance())
                .handle(
                    &owner(world.company_id),
                    to_registered(&world, world.antonio.id(), starts_on),
                )
                .await;

            if refused {
                assert_eq!(
                    message(result),
                    "Há ponto registrado em 18/11/2026. O novo tipo só pode começar depois desse dia."
                );
            } else {
                assert!(result.is_ok());
            }
        }
    }

    #[tokio::test]
    async fn refuses_the_same_kind_a_missing_date_and_a_date_up_to_the_admission() {
        let world = World::new();
        let actor = owner(world.company_id);
        let handle = async |request| {
            usecase(&world, "2026-11-20", world.finance())
                .handle(&actor, request)
                .await
        };

        let same = handle(to_day_laborer(world.antonio.id(), "2026-11-20")).await;
        let undated = handle(ChangeEmployeeKindRequest {
            starts_on: None,
            ..to_registered(&world, world.antonio.id(), "2026-11-20")
        })
        .await;
        let first_day = handle(to_registered(&world, world.antonio.id(), "2024-06-01")).await;

        assert_eq!(invalid_field(same), "kind");
        assert_eq!(invalid_field(undated), "starts_on");
        assert_eq!(
            message(first_day),
            "O novo tipo precisa começar depois de 01/06/2024, o primeiro dia no tipo atual."
        );
    }

    #[tokio::test]
    async fn a_record_already_ended_is_refused() {
        let world = World::new();
        let actor = owner(world.company_id);
        let change = async || {
            usecase(&world, "2026-11-20", world.finance())
                .handle(
                    &actor,
                    to_registered(&world, world.antonio.id(), "2026-11-20"),
                )
                .await
        };

        change().await.unwrap();

        assert_eq!(rule_code(change().await), "employee_already_ended");
    }

    #[tokio::test]
    async fn needs_both_employee_permissions_and_the_salary_ones_for_a_fixed_salary() {
        let world = World::new();
        let all = [
            "employee:update",
            "employee:create",
            "employee_payment:read",
            "employee_payment:create",
        ];
        for missing in all {
            let granted: Vec<&str> = all.into_iter().filter(|one| *one != missing).collect();
            let result = usecase(&world, "2026-11-20", world.finance())
                .handle(
                    &member(world.company_id, &granted),
                    to_registered(&world, world.antonio.id(), "2026-11-20"),
                )
                .await;

            assert!(
                matches!(result, Err(UseCaseError::Forbidden(code)) if code == missing),
                "{missing}"
            );
        }

        let without_salary = usecase(&world, "2026-11-20", world.finance())
            .handle(
                &member(world.company_id, &["employee:update", "employee:create"]),
                to_day_laborer(world.maria.id(), "2026-11-20"),
            )
            .await;
        assert!(without_salary.is_ok());
    }

    #[tokio::test]
    async fn an_employee_of_another_company_is_not_found() {
        let world = World::new();

        let result = usecase(&world, "2026-11-20", world.finance())
            .handle(
                &owner(Uuid::now_v7()),
                to_registered(&world, world.antonio.id(), "2026-11-20"),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("employee"))));
    }
}
