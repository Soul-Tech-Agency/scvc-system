pub mod access;
pub mod answer;
pub mod launches;
pub mod preview;
pub mod replaced;
pub mod run;
pub mod settled;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::{DirectoryCategoryKind, FinanceDirectory};
use crate::application::usecases::{rule, subjects};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::{
    self, CATEGORY_REQUIRED, SalaryTerms, last_due_month, reference_month_for, salary_window,
};

/// The month the schedule starts at when the salary is first set now (Erratum 4, E4-1):
/// asks finance only for an employee admitted before the current month. `Some(month)` is
/// the reference month finance already paid (the preview shows it).
pub(crate) async fn first_starts_month(
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    partner_id: Uuid,
    admitted_on: chrono::NaiveDate,
    current: Month,
) -> Result<(Month, Option<Month>), UseCaseError> {
    if !salary::first_set_needs_check(current, admitted_on) {
        return Ok((current, None));
    }
    let reference = salary::reference_month_for(current);
    let paid = finance
        .salary_payment_months(company_id, &[partner_id], &[reference.first_day()])
        .await?
        .contains(&(partner_id, reference.first_day()));
    Ok((
        salary::first_starts_month(current, admitted_on, paid),
        paid.then_some(reference),
    ))
}

/// The reference months of the employee's window, widened to C + 2, that finance already holds a registered
/// `Salário` for, of any origin (AC-33, AC-34). The window is the one `decide` will use for
/// the employee as he will be saved, so the answer covers every month it can launch. Read
/// before the transaction (E5-4). A month the ledger already holds is in the answer too;
/// `decide` never re-decides a held month, so no port flag tells the two origins apart.
pub(crate) async fn paid_reference_months(
    finance: &dyn FinanceDirectory,
    employee: &Employee,
    today: chrono::NaiveDate,
) -> Result<BTreeSet<Month>, UseCaseError> {
    let Some(terms) = employee.salary().filter(|_| !employee.is_removed()) else {
        return Ok(BTreeSet::new());
    };
    let window = salary_window(
        terms.starts_month(),
        employee.admitted_on(),
        employee.terminated_on(),
        today,
    );
    // S1's window plus S2's cap (C + 2), still within the termination bound (ADR 0015
    // Delta A.5): every month a ledger row can hold. `schedule` iterates the window only,
    // so the wider set launches nothing new; `ask_again` and the S2 ensure share it.
    let Some((first, last)) = window else {
        return Ok(BTreeSet::new());
    };
    let mut upper = last.max(Month::of(today).next().next());
    if let Some(terminated_on) = employee.terminated_on() {
        upper = upper.min(last_due_month(terminated_on));
    }
    let mut references: Vec<Month> = Vec::new();
    let mut month = first;
    while month <= upper {
        references.push(reference_month_for(month));
        month = month.next();
    }
    if references.is_empty() {
        return Ok(BTreeSet::new());
    }
    let days: Vec<chrono::NaiveDate> = references.iter().map(|month| month.first_day()).collect();
    let paid = finance
        .salary_payment_months(employee.company_id(), &[employee.partner_id()], &days)
        .await?;
    Ok(references
        .into_iter()
        .filter(|month| paid.contains(&(employee.partner_id(), month.first_day())))
        .collect())
}

pub const CATEGORY_KIND_MESSAGE: &str = "Escolha uma categoria de despesa.";

/// The salary category is an expense category of the company, not removed (Decision 13).
pub(crate) async fn check_category(
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    category_id: Uuid,
) -> Result<(), UseCaseError> {
    match finance
        .categories(company_id, &[category_id])
        .await?
        .get(&category_id)
    {
        None => Err(DomainError::Invalid {
            field: "salary_category_id",
            message: CATEGORY_REQUIRED.to_string(),
        }
        .into()),
        Some(category) if category.kind != DirectoryCategoryKind::Expense => {
            Err(rule("category_kind_mismatch", CATEGORY_KIND_MESSAGE))
        }
        Some(_) => Ok(()),
    }
}

fn terms_json(terms: Option<&SalaryTerms>) -> Value {
    terms.map_or(Value::Null, |terms| {
        json!({
            "amount": terms.amount(),
            "due_rule": terms.due_rule().as_str(),
            "pay_day": terms.pay_day(),
            "category_id": terms.category_id(),
            "starts_month": terms.starts_month().label(),
        })
    })
}

/// `staff.employee.salary_set` (Decision 11): the terms kept out of the register and
/// update records, readable only with `employee_payment:read`.
pub(crate) fn salary_set_action(
    actor: &Actor,
    before: Option<&SalaryTerms>,
    employee: &Employee,
) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        "staff.employee.salary_set",
        "employee",
        employee.id(),
    )
    .before(terms_json(before))
    .after(terms_json(employee.salary()))
    .personal_fields(["/amount", "/pay_day"])
    .read_permission(access::PAYMENT_READ)
    .subject_ids(subjects(employee))
}
