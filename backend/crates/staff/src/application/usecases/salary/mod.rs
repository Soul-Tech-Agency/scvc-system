pub mod access;
pub mod answer;
pub mod launches;
pub mod ledger;
pub mod preview;
pub mod run;
#[cfg(test)]
mod tests;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::{DirectoryCategoryKind, FinanceDirectory};
use crate::application::usecases::{rule, subjects};
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::value_objects::salary::{CATEGORY_REQUIRED, SalaryTerms};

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
