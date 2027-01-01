use std::collections::BTreeMap;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::month_range;
use crate::application::usecases::{Ports, Repositories, invalid};
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::paid_days::days_of;

type MonthTotals = (i64, BTreeMap<EmployeePaymentKind, i64>, i64);

fn overflow() -> UseCaseError {
    RepositoryError::Unexpected("the employee payment totals overflow".into()).into()
}

pub struct EmployeePaymentSummaryRequest {
    pub from_month: Option<String>,
    pub to_month: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeeMonth {
    pub employee_id: Uuid,
    pub employee_name: Option<String>,
    pub month: NaiveDate,
    pub total: i64,
    pub by_kind: BTreeMap<EmployeePaymentKind, i64>,
    pub days: Decimal,
}

pub struct EmployeePaymentSummaryResponse {
    pub data: Vec<EmployeeMonth>,
}

pub struct EmployeePaymentSummaryUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl EmployeePaymentSummaryUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: EmployeePaymentSummaryRequest,
    ) -> Result<EmployeePaymentSummaryResponse, UseCaseError> {
        actor.require("employee_payment:read")?;
        let (from_month, to_month) =
            month_range(request.from_month.as_deref(), request.to_month.as_deref())?;
        let from_month =
            from_month.ok_or_else(|| invalid("from_month", "Informe o mês inicial."))?;
        let to_month = to_month.ok_or_else(|| invalid("to_month", "Informe o mês final."))?;

        let payments = self
            .repositories
            .employee_payments
            .registered_between(actor.company_id(), from_month, to_month)
            .await?;
        let mut months: BTreeMap<(NaiveDate, Uuid), MonthTotals> = BTreeMap::new();
        for payment in &payments {
            let (total, by_kind, half_days) = months
                .entry((payment.reference_month(), payment.employee_id()))
                .or_default();
            let kind_total = by_kind.entry(payment.kind()).or_default();
            *total = total.checked_add(payment.amount()).ok_or_else(overflow)?;
            *kind_total = kind_total
                .checked_add(payment.amount())
                .ok_or_else(overflow)?;
            *half_days += payment.days().map_or(0, |days| i64::from(days.half_days()));
        }
        let mut employee_ids: Vec<Uuid> = months.keys().map(|(_, id)| *id).collect();
        employee_ids.sort();
        employee_ids.dedup();
        let names = if employee_ids.is_empty() {
            Default::default()
        } else {
            self.ports
                .partners
                .names(actor.company_id(), &employee_ids)
                .await?
        };
        let mut data: Vec<EmployeeMonth> = months
            .into_iter()
            .map(
                |((month, employee_id), (total, by_kind, half_days))| EmployeeMonth {
                    employee_id,
                    employee_name: names.get(&employee_id).cloned(),
                    month,
                    total,
                    by_kind,
                    days: days_of(half_days),
                },
            )
            .collect();
        data.sort_by(|a, b| {
            (a.month, &a.employee_name, a.employee_id).cmp(&(
                b.month,
                &b.employee_name,
                b.employee_id,
            ))
        });

        Ok(EmployeePaymentSummaryResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::employee_payment::cancel::{
        CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase,
    };
    use crate::application::usecases::employee_payment::tests::recorded;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::employee_payment::{EmployeePayment, EmployeePaymentRecord};

    fn request(from: &str, to: &str) -> EmployeePaymentSummaryRequest {
        EmployeePaymentSummaryRequest {
            from_month: Some(from.to_string()),
            to_month: Some(to.to_string()),
        }
    }

    #[tokio::test]
    async fn totals_each_employee_and_month_by_kind_with_the_days_of_the_daily_wages() {
        let kit = Kit::new();
        let maria = kit.employee("Maria");
        let jose = kit.employee("José");
        let antonio = kit.employee("Antônio");
        recorded(&kit, maria, "salary", "2026-09", 300_000).await;
        recorded(&kit, jose, "salary", "2026-09", 250_000).await;
        recorded(&kit, jose, "advance", "2026-09", 50_000).await;
        recorded(&kit, jose, "salary", "2026-10", 250_000).await;
        recorded(&kit, antonio, "daily_wage", "2026-09", 40_000).await;
        recorded(&kit, antonio, "daily_wage", "2026-09", 20_000).await;
        recorded(&kit, jose, "salary", "2026-11", 250_000).await;
        let canceled = recorded(&kit, maria, "bonus", "2026-09", 99_000).await;
        CancelEmployeePaymentUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                CancelEmployeePaymentRequest { id: canceled.id() },
            )
            .await
            .unwrap();

        let data = EmployeePaymentSummaryUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["employee_payment:read"]),
                request("2026-09", "2026-10"),
            )
            .await
            .unwrap()
            .data;

        let lines: Vec<(NaiveDate, &str, i64, Decimal)> = data
            .iter()
            .map(|line| {
                (
                    line.month,
                    line.employee_name.as_deref().unwrap(),
                    line.total,
                    line.days,
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                (date("2026-09-01"), "Antônio", 60_000, Decimal::from(6)),
                (date("2026-09-01"), "José", 300_000, Decimal::ZERO),
                (date("2026-09-01"), "Maria", 300_000, Decimal::ZERO),
                (date("2026-10-01"), "José", 250_000, Decimal::ZERO),
            ]
        );
        assert_eq!(
            data[1].by_kind,
            BTreeMap::from([
                (EmployeePaymentKind::Salary, 250_000),
                (EmployeePaymentKind::Advance, 50_000),
            ])
        );
    }

    fn at_largest(payment: &EmployeePayment) -> EmployeePayment {
        EmployeePayment::restore(EmployeePaymentRecord {
            id: payment.id(),
            company_id: payment.company_id(),
            employee_id: payment.employee_id(),
            kind: payment.kind(),
            reference_month: payment.reference_month(),
            amount: i64::MAX - 1,
            half_days: payment.days().map(|days| days.half_days()),
            due_on: payment.due_on(),
            category_id: payment.category_id(),
            notes: payment.notes().map(str::to_string),
            origin: payment.origin().kind().as_str().to_string(),
            origin_id: payment.origin().id(),
            status: payment.status(),
            version: payment.version(),
            created_at: payment.created_at(),
            gross_amount: None,
            deduction: None,
            lines: Vec::new(),
            goes_on: false,
            parts: Vec::new(),
        })
        .unwrap()
    }

    #[tokio::test]
    async fn totals_that_overflow_are_an_internal_error_instead_of_a_panic() {
        let kit = Kit::new();
        let maria = kit.employee("Maria");
        let mut stored = Vec::new();
        for kind in ["salary", "bonus", "salary"] {
            stored.push(at_largest(&recorded(&kit, maria, kind, "2026-09", 1).await));
        }
        kit.store.seed(|state| state.employee_payments = stored);

        let result =
            EmployeePaymentSummaryUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["employee_payment:read"]),
                    request("2026-09", "2026-09"),
                )
                .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
        ));
    }

    #[tokio::test]
    async fn both_months_are_required_and_reading_needs_the_permission() {
        let kit = Kit::new();
        let usecase =
            EmployeePaymentSummaryUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    EmployeePaymentSummaryRequest {
                        from_month: Some("2026-09".to_string()),
                        to_month: None,
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "to_month",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["finance_report:read"]),
                    request("2026-09", "2026-09")
                )
                .await,
            Err(UseCaseError::Forbidden("employee_payment:read"))
        ));
    }
}
