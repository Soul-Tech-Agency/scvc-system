pub mod advance_carries;
#[cfg(test)]
mod advance_carries_tests;
pub mod advance_carry;
#[cfg(test)]
mod advance_carry_tests;
pub mod advance_split;
#[cfg(test)]
mod advance_split_tests;
pub mod cancel;
#[cfg(test)]
mod closed_month_tests;
pub mod deduct_advances;
pub mod get;
pub mod list;
pub mod month_salary;
#[cfg(test)]
mod month_salary_tests;
pub mod register;
pub mod repeating_lines;
#[cfg(test)]
mod repeating_lines_tests;
pub mod salary_advances;
#[cfg(test)]
mod salary_advances_tests;
#[cfg(test)]
mod salary_amount_tests;
pub mod salary_month;
#[cfg(test)]
mod salary_month_tests;
pub mod salary_settled;
pub mod scheduled_salary;
pub mod set_salary_lines;
#[cfg(test)]
mod set_salary_lines_tests;
pub mod summary;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::UseCaseError;

use crate::application::usecases::{LabelIds, invalid};
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::value_objects::calendar::parse_month;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub fn employee_payment_json(payment: &EmployeePayment) -> serde_json::Value {
    json!({
        "id": payment.id(),
        "company_id": payment.company_id(),
        "employee_id": payment.employee_id(),
        "kind": payment.kind().as_str(),
        "reference_month": payment.reference_month(),
        "amount": payment.amount(),
        "days": payment.days().map(|days| days.days()),
        "due_on": payment.due_on(),
        "category_id": payment.category_id(),
        "notes": payment.notes(),
        "status": payment.status().as_str(),
        "created_at": payment.created_at(),
    })
}

pub fn month_range(
    from_month: Option<&str>,
    to_month: Option<&str>,
) -> Result<(Option<NaiveDate>, Option<NaiveDate>), UseCaseError> {
    let from = from_month
        .filter(|month| !month.is_empty())
        .map(|month| parse_month("from_month", month))
        .transpose()?;
    let to = to_month
        .filter(|month| !month.is_empty())
        .map(|month| parse_month("to_month", month))
        .transpose()?;
    if let (Some(from), Some(to)) = (from, to)
        && to < from
    {
        return Err(invalid(
            "to_month",
            "O mês final deve ser igual ou posterior ao inicial.",
        ));
    }
    Ok((from, to))
}

pub fn label_ids<'a>(payments: impl Iterator<Item = &'a EmployeePayment>) -> LabelIds {
    let mut ids = LabelIds::default();
    for payment in payments {
        ids.partners.push(payment.employee_id());
        ids.categories.push(payment.category_id());
        ids.titles.push(TitleOrigin::EmployeePayment(payment.id()));
    }
    ids
}

#[cfg(test)]
pub(crate) mod tests {
    use rust_decimal::Decimal;
    use uuid::Uuid;

    use super::register::{RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase};
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::employee_payment::EmployeePayment;

    pub async fn recorded(
        kit: &Kit,
        employee_id: Uuid,
        kind: &str,
        month: &str,
        amount: i64,
    ) -> EmployeePayment {
        let days = (kind == "daily_wage").then(|| Decimal::new(amount / 10_000, 0));
        RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterEmployeePaymentRequest {
                    retry: None,
                    employee_id,
                    kind: Some(kind.to_string()),
                    reference_month: Some(month.to_string()),
                    amount,
                    days,
                    category_id: kit.category("Salários").id(),
                    notes: None,
                    due_on: Some(date("2026-10-05")),
                    paid_from: None,
                },
            )
            .await
            .unwrap()
            .data
    }
}
