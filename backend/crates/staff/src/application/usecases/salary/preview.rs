use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{PreviousMonth, access, first_set, opened_by_admission};
use crate::application::ports::clock::Clock;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::application::usecases::require_or_hide;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::employment_kind::EmploymentKind;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::{
    PlannedMonth, SalaryChange, SalaryTerms, planned_months, salary_window,
};
use crate::enterprise::value_objects::salary_stops::SalaryStops;

pub struct SalaryPreviewRequest {
    pub kind: Option<String>,
    pub pay_day: Option<i64>,
    pub admitted_on: Option<NaiveDate>,
    pub employee_id: Option<Uuid>,
    /// On register: the person's partner, so the preview applies Erratum 4's first-set
    /// check (with `employee_id`, the employee's partner is used).
    pub partner_id: Option<Uuid>,
    /// As in the register and the update; `None` previews the default, already paid.
    pub previous_month_paid: Option<bool>,
}

pub struct SalaryPreviewResponse {
    pub today: NaiveDate,
    pub admitted_on: NaiveDate,
    pub months: Vec<PlannedMonth>,
    /// The reference months left out of `months` because finance already has a salary of the
    /// person in them.
    pub already_in_finance: Vec<Month>,
    /// The reference month finance already paid, which moved the start to next month.
    pub paid_reference_month: Option<Month>,
    /// The month to ask about before saving (FOL F2b).
    pub previous_month: Option<PreviousMonth>,
}

/// What the launcher would launch now, without saving (Decision 8, Q-D2): the months,
/// their due dates, and whether each is already overdue.
pub struct SalaryPreviewUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    ledger: Arc<dyn SalaryLedgerRepository>,
    finance: Arc<dyn FinanceDirectory>,
    clock: Arc<dyn Clock>,
}

fn invalid(field: &'static str, message: &str) -> UseCaseError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
    .into()
}

impl SalaryPreviewUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        ledger: Arc<dyn SalaryLedgerRepository>,
        finance: Arc<dyn FinanceDirectory>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            employee_repository,
            ledger,
            finance,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SalaryPreviewRequest,
    ) -> Result<SalaryPreviewResponse, UseCaseError> {
        if !actor.has("employee:create") && !actor.has("employee:update") {
            return Err(UseCaseError::Forbidden("employee:create"));
        }
        access::require_read(actor)?;

        let today = date_of(self.clock.now());
        let kind = EmploymentKind::parse(
            request
                .kind
                .as_deref()
                .map(str::trim)
                .ok_or_else(|| invalid("kind", "Informe o tipo do funcionário."))?,
        )?;
        let admitted_on = request
            .admitted_on
            .ok_or_else(|| invalid("admitted_on", "Informe a data de admissão."))?;
        let mut starts_month = Month::of(today);
        let mut moved_back = None;
        let mut has_terms = false;
        let mut partner_id = request.partner_id;
        let mut terminated_on = None;
        let mut held = BTreeSet::new();
        let mut stops = SalaryStops::default();
        if let Some(employee_id) = request.employee_id {
            require_or_hide(
                actor,
                "employee:read",
                self.employee_repository.as_ref(),
                today,
            )
            .await?;
            let mut employee = self
                .employee_repository
                .find_by_id(actor.company_id(), employee_id)
                .await?
                .ok_or(UseCaseError::NotFound("employee"))?;
            if let Some(terms) = employee.salary() {
                starts_month = terms.starts_month();
                has_terms = true;
            }
            partner_id = Some(employee.partner_id());
            terminated_on = employee.terminated_on();
            held = self
                .ledger
                .held_months(actor.company_id(), employee_id)
                .await?
                .into_iter()
                .collect();
            stops = self.ledger.stops(actor.company_id(), employee_id).await?;
            let admitted_before = employee.admitted_on();
            if has_terms && admitted_on < admitted_before {
                employee.change_admission(admitted_on);
                moved_back = Some((employee, admitted_before));
            }
        }
        let Some(mut terms) = SalaryTerms::apply(
            kind,
            None,
            &SalaryChange {
                amount: Some(Some(1)),
                pay_day: request.pay_day.map(Some),
                category_id: Some(Some(Uuid::nil())),
            },
            true,
            starts_month,
        )
        .or_else(|error| match (kind, &error) {
            (
                EmploymentKind::DayLaborer,
                DomainError::Invalid {
                    field: "salary", ..
                },
            ) => Ok(None),
            _ => Err(error),
        })?
        else {
            return Ok(SalaryPreviewResponse {
                today,
                admitted_on,
                months: Vec::new(),
                already_in_finance: Vec::new(),
                paid_reference_month: None,
                previous_month: None,
            });
        };
        let mut paid_reference_month = None;
        let mut previous_month = None;
        if !has_terms {
            let first = first_set(
                self.finance.as_ref(),
                actor.company_id(),
                partner_id,
                admitted_on,
                terms,
                today,
                request.previous_month_paid,
            )
            .await?;
            terms = first.terms;
            paid_reference_month = first.paid_reference_month;
            previous_month = first.previous_month;
        } else if let Some((employee, admitted_before)) = &moved_back {
            let opened = opened_by_admission(
                self.finance.as_ref(),
                employee,
                terms,
                *admitted_before,
                |month| held.contains(&month.due_month) || stops.covers(month.reference_month),
                today,
                request.previous_month_paid,
            )
            .await?;
            terms = opened.terms;
            previous_month = opened.previous_month;
        }
        let planned = planned_months(
            terms.due_rule(),
            salary_window(terms.starts_month(), admitted_on, terminated_on, today),
        )?;
        let paid = match partner_id {
            Some(partner_id) if !planned.is_empty() => {
                let days: Vec<NaiveDate> = planned
                    .iter()
                    .map(|month| month.reference_month.first_day())
                    .collect();
                self.finance
                    .salary_payment_months(actor.company_id(), &[partner_id], &days)
                    .await?
                    .into_iter()
                    .map(|(_, month)| month)
                    .collect()
            }
            _ => std::collections::BTreeSet::new(),
        };
        let (in_finance, months): (Vec<_>, Vec<_>) = planned
            .into_iter()
            .filter(|month| {
                !held.contains(&month.due_month) && !stops.covers(month.reference_month)
            })
            .partition(|month| paid.contains(&month.reference_month.first_day()));
        Ok(SalaryPreviewResponse {
            today,
            admitted_on,
            months,
            already_in_finance: in_finance
                .iter()
                .map(|month| month.reference_month)
                .collect(),
            paid_reference_month,
            previous_month,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::usecases::fixtures::{World, at, date, invalid_field, member, owner};

    fn usecase(world: &World, today: &str) -> SalaryPreviewUseCase {
        usecase_with(world, today, world.finance())
    }

    fn usecase_with(
        world: &World,
        today: &str,
        finance: crate::application::ports::fakes::finance_directory::FakeFinanceDirectory,
    ) -> SalaryPreviewUseCase {
        SalaryPreviewUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(finance),
            Arc::new(FixedClock(at(date(today), "10:00"))),
        )
    }

    fn request(kind: &str, pay_day: Option<i64>, admitted_on: &str) -> SalaryPreviewRequest {
        SalaryPreviewRequest {
            kind: Some(kind.to_string()),
            pay_day,
            admitted_on: Some(date(admitted_on)),
            employee_id: None,
            partner_id: None,
            previous_month_paid: None,
        }
    }

    #[tokio::test]
    async fn a_registered_admitted_before_gets_november_on_07_11_and_december_on_05_12() {
        let world = World::new();

        let preview = usecase(&world, "2026-11-04")
            .handle(
                &owner(world.company_id),
                request("registered", None, "2024-03-01"),
            )
            .await
            .unwrap();

        assert_eq!(preview.today, date("2026-11-04"));
        let months: Vec<(String, NaiveDate)> = preview
            .months
            .iter()
            .map(|month| (month.due_month.label(), month.due_on))
            .collect();
        assert_eq!(
            months,
            [
                ("2026-11".to_string(), date("2026-11-07")),
                ("2026-12".to_string(), date("2026-12-05")),
            ]
        );
    }

    #[tokio::test]
    async fn a_new_hire_gets_his_first_two_months_the_admission_month_first() {
        let world = World::new();

        let preview = usecase(&world, "2026-11-04")
            .handle(
                &owner(world.company_id),
                request("registered", None, "2026-11-04"),
            )
            .await
            .unwrap();

        let months: Vec<(String, String, NaiveDate)> = preview
            .months
            .iter()
            .map(|month| {
                (
                    month.due_month.label(),
                    month.reference_month.label(),
                    month.due_on,
                )
            })
            .collect();
        assert_eq!(
            months,
            [
                (
                    "2026-12".to_string(),
                    "2026-11".to_string(),
                    date("2026-12-05")
                ),
                (
                    "2027-01".to_string(),
                    "2026-12".to_string(),
                    date("2027-01-07")
                ),
            ]
        );
    }

    #[tokio::test]
    async fn a_pj_on_day_10_and_a_diarista_with_nothing() {
        let world = World::new();
        let usecase = usecase(&world, "2026-11-20");
        let actor = owner(world.company_id);

        let pj = usecase
            .handle(
                &actor,
                SalaryPreviewRequest {
                    previous_month_paid: Some(false),
                    ..request("contractor", Some(10), "2024-03-01")
                },
            )
            .await
            .unwrap();
        let diarista = usecase
            .handle(&actor, request("day_laborer", None, "2026-11-01"))
            .await
            .unwrap();
        let without_day = usecase
            .handle(&actor, request("contractor", None, "2026-11-01"))
            .await;

        assert_eq!(pj.months[0].due_on, date("2026-11-10"));
        assert_eq!(pj.months[1].due_on, date("2026-12-10"));
        assert!(diarista.months.is_empty());
        assert_eq!(invalid_field(without_day), "pay_day");
    }

    #[tokio::test]
    async fn a_partner_whose_reference_month_is_paid_starts_next_month() {
        let world = World::new();
        let paid =
            world
                .finance()
                .salary_paid(world.company_id, world.carlos_partner, date("2026-10-01"));
        let with_partner = |partner_id| SalaryPreviewRequest {
            partner_id: Some(partner_id),
            ..request("registered", None, "2024-03-01")
        };

        let moved = usecase_with(&world, "2026-11-04", paid.clone())
            .handle(&owner(world.company_id), with_partner(world.carlos_partner))
            .await
            .unwrap();
        let other = usecase_with(&world, "2026-11-04", paid)
            .handle(&owner(world.company_id), with_partner(world.pedro_partner))
            .await
            .unwrap();

        let months = |preview: &SalaryPreviewResponse| {
            preview
                .months
                .iter()
                .map(|month| month.due_month.label())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            months(&moved),
            ["2026-12", "2027-01"],
            "still two open launches (Q1)"
        );
        assert_eq!(
            moved.paid_reference_month.map(Month::label).as_deref(),
            Some("2026-10")
        );
        assert_eq!(months(&other), ["2026-11", "2026-12"]);
        assert_eq!(other.paid_reference_month, None);
    }

    #[tokio::test]
    async fn a_month_past_its_due_date_is_asked_about_and_starts_as_already_paid() {
        let world = World::new();
        let usecase = usecase(&world, "2026-11-20");
        let answered = |previous_month_paid| SalaryPreviewRequest {
            previous_month_paid,
            ..request("registered", None, "2026-03-02")
        };
        let due = |preview: &SalaryPreviewResponse| {
            preview
                .months
                .iter()
                .map(|month| month.due_on)
                .collect::<Vec<_>>()
        };

        let silent = usecase
            .handle(&owner(world.company_id), answered(None))
            .await
            .unwrap();
        let unpaid = usecase
            .handle(&owner(world.company_id), answered(Some(false)))
            .await
            .unwrap();

        let october = |paid| PreviousMonth {
            since: Month::parse("2026-10").unwrap(),
            reference_month: Month::parse("2026-10").unwrap(),
            due_on: date("2026-11-07"),
            paid,
        };
        assert_eq!(silent.previous_month, Some(october(true)));
        assert_eq!(due(&silent), [date("2026-12-05"), date("2027-01-07")]);
        assert_eq!(unpaid.previous_month, Some(october(false)));
        assert_eq!(due(&unpaid), [date("2026-11-07"), date("2026-12-05")]);
    }

    #[tokio::test]
    async fn nothing_is_asked_before_the_due_date_for_a_new_hire_or_a_month_paid_in_finance() {
        let world = World::new();
        let paid =
            world
                .finance()
                .salary_paid(world.company_id, world.carlos_partner, date("2026-10-01"));
        let actor = owner(world.company_id);

        let not_due = usecase(&world, "2026-11-07")
            .handle(&actor, request("registered", None, "2026-03-02"))
            .await
            .unwrap();
        let new_hire = usecase(&world, "2026-11-20")
            .handle(&actor, request("registered", None, "2026-11-03"))
            .await
            .unwrap();
        let in_finance = usecase_with(&world, "2026-11-20", paid)
            .handle(
                &actor,
                SalaryPreviewRequest {
                    partner_id: Some(world.carlos_partner),
                    ..request("registered", None, "2026-03-02")
                },
            )
            .await
            .unwrap();

        assert_eq!(not_due.previous_month, None);
        assert_eq!(new_hire.previous_month, None);
        assert_eq!(in_finance.previous_month, None);
        assert_eq!(
            in_finance.paid_reference_month,
            Some(Month::parse("2026-10").unwrap())
        );
    }

    #[tokio::test]
    async fn a_month_with_a_salary_of_the_person_in_finance_is_said_apart() {
        let world = World::new();
        let paid =
            world
                .finance()
                .salary_paid(world.company_id, world.carlos_partner, date("2026-11-01"));

        let preview = usecase_with(&world, "2026-11-20", paid)
            .handle(
                &owner(world.company_id),
                SalaryPreviewRequest {
                    partner_id: Some(world.carlos_partner),
                    ..request("registered", None, "2026-11-20")
                },
            )
            .await
            .unwrap();

        let labels = |months: Vec<Month>| months.into_iter().map(Month::label).collect::<Vec<_>>();
        assert_eq!(
            labels(
                preview
                    .months
                    .iter()
                    .map(|month| month.reference_month)
                    .collect()
            ),
            ["2026-12"]
        );
        assert_eq!(labels(preview.already_in_finance), ["2026-11"]);
    }

    #[tokio::test]
    async fn an_employee_id_also_needs_employee_read() {
        let world = World::new();
        let usecase = usecase(&world, "2026-11-04");
        let with_id = || SalaryPreviewRequest {
            employee_id: Some(world.jose.id()),
            ..request("registered", None, "2024-03-01")
        };

        let without = usecase
            .handle(
                &member(
                    world.company_id,
                    &["employee:update", "employee_payment:read"],
                ),
                with_id(),
            )
            .await;
        let with = usecase
            .handle(
                &member(
                    world.company_id,
                    &["employee:update", "employee:read", "employee_payment:read"],
                ),
                with_id(),
            )
            .await;

        assert!(matches!(
            without,
            Err(UseCaseError::Forbidden("employee:read"))
        ));
        assert!(with.is_ok());
    }

    #[tokio::test]
    async fn needs_a_register_or_update_permission_and_employee_payment_read() {
        let world = World::new();
        let usecase = usecase(&world, "2026-11-04");
        let call = |granted: &'static [&'static str]| {
            let actor = member(world.company_id, granted);
            let usecase = &usecase;
            async move {
                usecase
                    .handle(&actor, request("registered", None, "2026-11-04"))
                    .await
            }
        };

        assert!(matches!(
            call(&["employee_payment:read"]).await,
            Err(UseCaseError::Forbidden("employee:create"))
        ));
        assert!(matches!(
            call(&["employee:create"]).await,
            Err(UseCaseError::Forbidden("employee_payment:read"))
        ));
        assert!(
            call(&["employee:update", "employee_payment:read"])
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn the_preview_leaves_out_a_month_already_paid_by_hand() {
        let world = World::new();
        let finance =
            world
                .finance()
                .salary_paid(world.company_id, world.carlos_partner, date("2026-11-01"));
        let mut asked = request("registered", None, "2026-11-04");
        asked.partner_id = Some(world.carlos_partner);

        let preview = usecase_with(&world, "2026-11-04", finance)
            .handle(&owner(world.company_id), asked)
            .await
            .unwrap();

        let months: Vec<String> = preview
            .months
            .iter()
            .map(|month| month.due_month.label())
            .collect();
        assert_eq!(
            months,
            ["2027-01"],
            "a new hire's December refers to November, which is paid"
        );
    }
}
