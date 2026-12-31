//! FOL F1 (FOL-31): the advances of a reference month come off its scheduled salary, after the
//! lines the accountant typed (FOL F3). The salary
//! keeps its gross and pays what is left; each advance keeps what it took. A salary with any
//! settlement never changes, and a manual Salário is paid as it was typed.

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::salary_line::SalaryLine;

fn advances(month: &[EmployeePayment]) -> impl Iterator<Item = &EmployeePayment> {
    month
        .iter()
        .filter(|payment| payment.kind() == EmployeePaymentKind::Advance)
}

/// The month's advances taken off no registered salary, in the order they were recorded. The ones
/// that go on to other months are counted apart (`advance_carry`), here and in `deducted_from`.
pub fn undeducted(month: &[EmployeePayment]) -> Vec<EmployeePayment> {
    in_order(advances(month).filter(|advance| {
        !advance.goes_on()
            && advance.deduction().is_none_or(|deduction| {
                !month
                    .iter()
                    .any(|payment| payment.id() == deduction.salary_id)
            })
    }))
}

pub fn deducted_from(month: &[EmployeePayment], salary_id: Uuid) -> Vec<EmployeePayment> {
    in_order(advances(month).filter(|advance| {
        !advance.goes_on()
            && advance
                .deduction()
                .is_some_and(|deduction| deduction.salary_id == salary_id)
    }))
}

fn in_order<'a>(advances: impl Iterator<Item = &'a EmployeePayment>) -> Vec<EmployeePayment> {
    let mut advances: Vec<EmployeePayment> = advances.cloned().collect();
    sort(&mut advances);
    advances
}

fn sort(advances: &mut [EmployeePayment]) {
    advances.sort_by_key(|advance| (advance.created_at(), advance.id()));
}

/// The salary's payable while it may still change: not removed and with no settlement at all.
pub async fn open_title(
    repositories: &Repositories,
    salary: &EmployeePayment,
) -> Result<Option<Title>, UseCaseError> {
    Ok(repositories
        .titles
        .find_employee_payment_title_any(salary.company_id(), salary.id())
        .await?
        .filter(|title| !title.is_removed() && !title.has_settlements()))
}

/// What the salary pays from its gross, its lines and `advances`. It differs from the stored amount
/// when an advance was canceled while the salary had a payment, reversed since.
pub fn amount_due(
    salary: &EmployeePayment,
    advances: &[EmployeePayment],
) -> Result<i64, UseCaseError> {
    let mut due = salary.clone();
    due.change_scheduled_salary_amount(salary.gross(), &mut advances.to_vec())?;
    Ok(due.amount())
}

pub fn lines_json(lines: &[SalaryLine]) -> Value {
    lines
        .iter()
        .map(|line| {
            json!({
                "name": line.name(),
                "kind": line.kind().as_str(),
                "amount": line.amount(),
                "notes": line.notes(),
                "repeating": line.is_repeating(),
                "rate": line.rate().map(|rate| rate.as_decimal()),
            })
        })
        .collect()
}

pub struct Recompute<'a> {
    pub salary: &'a EmployeePayment,
    pub title: Title,
    pub gross: i64,
    /// Every advance that comes off the salary from now on, stored already.
    pub advances: Vec<EmployeePayment>,
    /// The advance being recorded in the same commit.
    pub added: Option<EmployeePayment>,
    /// Every line of the salary from now on; `None` keeps them.
    pub lines: Option<Vec<SalaryLine>>,
    /// What made the salary change, for the audit.
    pub cause: Value,
}

/// Puts in `changes` the salary, its payable and the stored advances whose deduction changed.
/// Answers the advance being recorded, with its deduction.
pub fn recompute(
    actor: &Actor,
    request: Recompute<'_>,
    changes: &mut Changes,
) -> Result<Option<EmployeePayment>, UseCaseError> {
    let Recompute {
        salary: stored,
        mut title,
        gross,
        advances: before,
        added,
        lines,
        cause,
    } = request;
    let mut advances = before.clone();
    advances.extend(added);
    sort(&mut advances);
    let mut salary = stored.clone();
    if let Some(lines) = lines {
        salary.set_lines(lines, gross, &advances)?;
    }
    salary.change_scheduled_salary_amount(gross, &mut advances)?;
    title.change_scheduled_salary_amount(salary.amount())?;

    let mut old = json!({ "amount": stored.amount() });
    let mut after = cause;
    after["amount"] = json!(salary.amount());
    after["title_id"] = json!(title.id());
    let mut personal = vec!["/amount"];
    if stored.gross_amount().is_some() || salary.gross_amount().is_some() {
        old["gross_amount"] = json!(stored.gross());
        after["gross_amount"] = json!(salary.gross());
        personal.push("/gross_amount");
    }
    if stored.lines() != salary.lines() {
        old["lines"] = lines_json(stored.lines());
        after["lines"] = lines_json(salary.lines());
        personal.push("/lines");
    }
    changes.actions.push(
        ActionPerformed::new(
            actor,
            "finance.employee_payment.salary_amount_change",
            "employee_payment",
            salary.id(),
        )
        .before(old)
        .after(after)
        .personal_fields(personal)
        .read_permission("employee_payment:read")
        .subject_ids([salary.employee_id()]),
    );
    changes.employee_payments.push(Stored::Changed(salary));
    changes.titles.push(Stored::Changed(title));

    let mut recorded = None;
    for advance in advances {
        match before.iter().find(|stored| stored.id() == advance.id()) {
            None => recorded = Some(advance),
            Some(stored) if *stored != advance => {
                changes.employee_payments.push(Stored::Changed(advance));
            }
            Some(_) => {}
        }
    }
    Ok(recorded)
}
