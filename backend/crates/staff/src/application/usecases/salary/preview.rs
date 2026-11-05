use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::access;
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::application::usecases::require_or_hide;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::employment_kind::EmploymentKind;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::{
    PlannedMonth, SalaryChange, SalaryTerms, planned_months, salary_window,
};

pub struct SalaryPreviewRequest {
    pub kind: Option<String>,
    pub pay_day: Option<i64>,
    pub admitted_on: Option<NaiveDate>,
    pub employee_id: Option<Uuid>,
}

pub struct SalaryPreviewResponse {
    pub today: NaiveDate,
    pub months: Vec<PlannedMonth>,
}

/// What the launcher would launch now, without saving (Decision 8, Q-D2): the months,
/// their due dates, and whether each is already overdue.
pub struct SalaryPreviewUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    ledger: Arc<dyn SalaryLedgerRepository>,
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
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            employee_repository,
            ledger,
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
        let mut terminated_on = None;
        let mut held = BTreeSet::new();
        if let Some(employee_id) = request.employee_id {
            require_or_hide(
                actor,
                "employee:read",
                self.employee_repository.as_ref(),
                today,
            )
            .await?;
            let employee = self
                .employee_repository
                .find_by_id(actor.company_id(), employee_id)
                .await?
                .ok_or(UseCaseError::NotFound("employee"))?;
            if let Some(terms) = employee.salary() {
                starts_month = terms.starts_month();
            }
            terminated_on = employee.terminated_on();
            held = self
                .ledger
                .held_months(actor.company_id(), employee_id)
                .await?
                .into_iter()
                .collect();
        }
        let Some(terms) = SalaryTerms::apply(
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
                months: Vec::new(),
            });
        };
        let months = planned_months(
            terms.due_rule(),
            salary_window(starts_month, admitted_on, terminated_on, today),
        )?
        .into_iter()
        .filter(|planned| !held.contains(&planned.due_month))
        .collect();
        Ok(SalaryPreviewResponse { today, months })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::usecases::fixtures::{World, at, date, invalid_field, member, owner};

    fn usecase(world: &World, today: &str) -> SalaryPreviewUseCase {
        SalaryPreviewUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(FixedClock(at(date(today), "10:00"))),
        )
    }

    fn request(kind: &str, pay_day: Option<i64>, admitted_on: &str) -> SalaryPreviewRequest {
        SalaryPreviewRequest {
            kind: Some(kind.to_string()),
            pay_day,
            admitted_on: Some(date(admitted_on)),
            employee_id: None,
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
            .handle(&actor, request("contractor", Some(10), "2024-03-01"))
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
}
