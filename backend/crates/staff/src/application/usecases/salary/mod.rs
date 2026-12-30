pub mod access;
pub mod answer;
pub mod edit_amount;
pub mod launches;
pub mod preview;
pub mod replaced;
pub mod resume;
pub mod run;
pub mod settled;
pub mod stop;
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
    self, CATEGORY_REQUIRED, PlannedMonth, SalaryTerms, last_due_month, planned_months,
    reference_month_for, salary_window,
};

/// The months already past their due date that a change would launch, with no payment in
/// finance: the member says whether they were paid (FOL F2b). A first salary opens one; an
/// admission moved back may open more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviousMonth {
    /// The first of the reference months; the same as `reference_month` when there is one.
    pub since: Month,
    pub reference_month: Month,
    pub due_on: chrono::NaiveDate,
    pub paid: bool,
}

impl PreviousMonth {
    fn question(&self) -> String {
        let label = |month: Month| month.first_day().format("%m/%Y");
        let due_on = self.due_on.format("%d/%m/%Y");
        if self.since == self.reference_month {
            format!(
                "Diga se o salário de {}, que venceu em {due_on}, já foi pago.",
                label(self.since)
            )
        } else {
            format!(
                "Diga se os salários de {} a {}, vencidos até {due_on}, já foram pagos.",
                label(self.since),
                label(self.reference_month)
            )
        }
    }
}

/// What setting a salary for the first time, or moving the admission back, decides.
pub(crate) struct FirstSet {
    pub terms: SalaryTerms,
    /// The reference month finance already paid (the preview shows it).
    pub paid_reference_month: Option<Month>,
    pub previous_month: Option<PreviousMonth>,
}

impl FirstSet {
    /// A write never guesses: with a month to ask about, no answer is a refusal.
    pub fn answered(self, previous_month_paid: Option<bool>) -> Result<Self, UseCaseError> {
        match (self.previous_month, previous_month_paid) {
            (Some(month), None) => Err(rule("previous_month_unanswered", &month.question())),
            _ => Ok(self),
        }
    }
}

/// The terms as the schedule starts them when the salary is first set now (Erratum 4, E4-1):
/// asks finance only for an employee admitted before the current month. A month finance
/// already paid is left out; one past its due date is too, unless `previous_month_paid` is
/// `Some(false)` (FOL F2b).
pub(crate) async fn first_set(
    finance: &dyn FinanceDirectory,
    company_id: Uuid,
    partner_id: Option<Uuid>,
    admitted_on: chrono::NaiveDate,
    terms: SalaryTerms,
    today: chrono::NaiveDate,
    previous_month_paid: Option<bool>,
) -> Result<FirstSet, UseCaseError> {
    let current = Month::of(today);
    if !salary::first_set_needs_check(current, admitted_on) {
        return Ok(FirstSet {
            terms: terms.starting(current),
            paid_reference_month: None,
            previous_month: None,
        });
    }
    let reference = salary::reference_month_for(current);
    let in_finance = match partner_id {
        Some(partner_id) => finance
            .salary_payment_months(company_id, &[partner_id], &[reference.first_day()])
            .await?
            .contains(&(partner_id, reference.first_day())),
        None => false,
    };
    let due_on = terms.due_rule().due_on(current)?;
    let previous_month = (!in_finance && due_on < today).then_some(PreviousMonth {
        since: reference,
        reference_month: reference,
        due_on,
        paid: previous_month_paid.unwrap_or(true),
    });
    let informed = previous_month
        .filter(|month| month.paid)
        .map(|month| month.reference_month);
    let starts_month =
        salary::first_starts_month(current, admitted_on, in_finance || informed.is_some());
    Ok(FirstSet {
        terms: terms.starting(starts_month).informing_paid(informed),
        paid_reference_month: in_finance.then_some(reference),
        previous_month,
    })
}

/// The month of a stop or a resume.
pub(crate) fn required_month(month: Option<&str>) -> Result<Month, UseCaseError> {
    let text = month
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| DomainError::Invalid {
            field: "month",
            message: "Informe o mês.".to_string(),
        })?;
    Ok(Month::parse(text)?)
}

/// A month still being launched is a conflict to retry, not invalid data.
pub(crate) fn pending_is_a_conflict(error: UseCaseError) -> UseCaseError {
    match error {
        UseCaseError::Domain(DomainError::Rule {
            code: "salary_launch_pending",
            message,
        }) => UseCaseError::Conflict {
            code: "salary_launch_pending",
            message,
        },
        other => other,
    }
}

/// The terms after an admission moved back from `admitted_before`: the months it opens past
/// their due date, not `taken` by the ledger or by a stop and not in finance, are
/// asked about as at a first set (FOL F2b). `employee` has the new admission.
pub(crate) async fn opened_by_admission(
    finance: &dyn FinanceDirectory,
    employee: &Employee,
    terms: SalaryTerms,
    admitted_before: chrono::NaiveDate,
    taken: impl Fn(&PlannedMonth) -> bool,
    today: chrono::NaiveDate,
    previous_month_paid: Option<bool>,
) -> Result<FirstSet, UseCaseError> {
    let first_before = salary::first_due_month(terms.starts_month(), admitted_before);
    let window = salary_window(
        terms.starts_month(),
        employee.admitted_on(),
        employee.terminated_on(),
        today,
    );
    let in_finance = paid_reference_months(finance, employee, today).await?;
    let opened: Vec<PlannedMonth> = planned_months(terms.due_rule(), window)?
        .into_iter()
        .filter(|month| {
            month.due_month < first_before
                && month.due_on < today
                && !taken(month)
                && !in_finance.contains(&month.reference_month)
        })
        .collect();
    let previous_month = opened
        .first()
        .zip(opened.last())
        .map(|(first, last)| PreviousMonth {
            since: first.reference_month,
            reference_month: last.reference_month,
            due_on: last.due_on,
            paid: previous_month_paid.unwrap_or(true),
        });
    let terms = match (previous_month, opened.last()) {
        (Some(month), Some(last)) if month.paid => terms
            .starting(last.due_month.next())
            .informing_paid(Some(month.reference_month)),
        _ => terms,
    };
    Ok(FirstSet {
        terms,
        paid_reference_month: None,
        previous_month,
    })
}

/// The reference months from the admission on whose `Salário` has a payment in finance, partial
/// included. Read before the transaction (E5-4).
pub(crate) async fn months_with_payment(
    finance: &dyn FinanceDirectory,
    employee: &Employee,
) -> Result<BTreeSet<Month>, UseCaseError> {
    if employee.salary().is_none() || employee.is_removed() {
        return Ok(BTreeSet::new());
    }
    Ok(finance
        .salary_payments_since(
            employee.company_id(),
            employee.partner_id(),
            Month::of(employee.admitted_on()).first_day(),
        )
        .await?
        .into_iter()
        .filter(|payment| payment.has_settlement)
        .map(|payment| Month::of(payment.reference_month))
        .collect())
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
/// update records, readable only with `employee_payment:read`. A change that asked about the
/// previous months records the answer (FOL F2b).
pub(crate) fn salary_set_action(
    actor: &Actor,
    before: Option<&SalaryTerms>,
    employee: &Employee,
    previous_month: Option<PreviousMonth>,
) -> ActionPerformed {
    let mut after = terms_json(employee.salary());
    if let Some(previous) = previous_month {
        after["previous_month"] = json!(previous.reference_month.label());
        after["previous_month_since"] = json!(previous.since.label());
        after["previous_month_paid"] = json!(previous.paid);
    }
    ActionPerformed::new(
        actor,
        "staff.employee.salary_set",
        "employee",
        employee.id(),
    )
    .before(terms_json(before))
    .after(after)
    .personal_fields(["/amount", "/pay_day"])
    .read_permission(access::PAYMENT_READ)
    .subject_ids(subjects(employee))
}
