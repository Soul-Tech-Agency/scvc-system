//! #183: an advance recorded while [`ADVANCE_CARRY_ACTIVE`] goes on to the next automatic salaries
//! until it is taken in full. Each write over an employee's salaries or advances ends in
//! [`count_again`], which counts these advances over every salary that can still change.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::unit_of_work::{AdvanceCarryChange, Changes, Stored};
use crate::application::usecases::period_lock::{closed_months, due_months};
use crate::application::usecases::{Repositories, brl, rule};
use crate::enterprise::entities::employee_payment::{Deduction, EmployeePayment};
use crate::enterprise::entities::title::Title;
use crate::enterprise::services::advance_carry::{CarryAdvance, CarrySalary, carry};
use crate::enterprise::value_objects::calendar::format_month;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::salary_line::{
    DEDUCTIONS_EXCEED, SalaryLine, SalaryLineKind,
};
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// Whether a new advance goes on to the next months. On only after the version that reads the parts
/// is in use, with the screens that show them (#183). The advances already marked go on without it.
pub const ADVANCE_CARRY_ACTIVE: bool = false;

/// What the advances that go on took off the salary.
pub async fn carried_into(
    repositories: &Repositories,
    salary: &EmployeePayment,
) -> Result<i64, UseCaseError> {
    let history = repositories
        .employee_payments
        .salary_history(salary.company_id(), salary.employee_id())
        .await?;
    Ok(history
        .registered
        .iter()
        .filter(|payment| payment.goes_on())
        .flat_map(EmployeePayment::takes)
        .filter(|take| take.salary_id == salary.id())
        .map(|take| take.amount)
        .sum())
}

/// Over what `changes` already leaves, puts in it the salaries, bills and advances whose parts
/// changed. A salary with a payment, or of a closed month, keeps what it took; when the act itself
/// writes one, its months go with it, so the closed one refuses. Nothing changes for an employee
/// without an advance that goes on.
pub async fn count_again(
    repositories: &Repositories,
    actor: &Actor,
    employee_id: Uuid,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    let company_id = actor.company_id();
    let history = repositories
        .employee_payments
        .salary_history(company_id, employee_id)
        .await?;
    let mut payments = history.registered.clone();
    let mut canceled = Vec::new();
    for change in &changes.employee_payments {
        let payment = change.entity();
        payments.retain(|stored| stored.id() != payment.id());
        if payment.is_canceled() {
            canceled.push(payment.clone());
        } else {
            payments.push(payment.clone());
        }
    }
    let carries = history
        .registered
        .iter()
        .chain(&payments)
        .any(EmployeePayment::goes_on);
    if !carries && !ADVANCE_CARRY_ACTIVE {
        return Ok(());
    }
    payments.sort_by_key(|payment| {
        (
            payment.reference_month(),
            payment.created_at(),
            payment.id(),
        )
    });

    let origins: Vec<TitleOrigin> = history
        .registered
        .iter()
        .filter(|payment| payment.is_scheduled_salary())
        .map(|payment| TitleOrigin::EmployeePayment(payment.id()))
        .collect();
    let stored_titles = repositories.titles.by_origins(company_id, &origins).await?;
    let mut titles: HashMap<TitleOrigin, Title> = stored_titles
        .iter()
        .map(|title| (title.origin(), title.clone()))
        .collect();
    for change in &changes.titles {
        titles.insert(change.entity().origin(), change.entity().clone());
    }
    let scheduled: Vec<&EmployeePayment> = payments
        .iter()
        .filter(|payment| payment.is_scheduled_salary())
        .collect();
    let unpaid: HashMap<Uuid, (&Title, Vec<PeriodTouch>)> = scheduled
        .iter()
        .filter_map(|salary| {
            let title = titles
                .get(&TitleOrigin::EmployeePayment(salary.id()))
                .filter(|title| !title.is_removed() && !title.has_settlements())?;
            let mut touches = vec![PeriodTouch::month(company_id, salary.reference_month())];
            touches.extend(due_months(title));
            Some((salary.id(), (title, touches)))
        })
        .collect();
    let months: Vec<_> = unpaid
        .values()
        .flat_map(|(_, touches)| touches.iter().map(|touch| touch.month))
        .collect();
    let closed = closed_months(repositories, company_id, &months).await?;

    let mut salaries = Vec::new();
    for salary in &scheduled {
        let open = unpaid
            .get(&salary.id())
            .is_some_and(|(_, touches)| !touches.iter().any(|touch| closed.contains(&touch.month)));
        let left = if open {
            let ordinary: i64 = payments
                .iter()
                .filter(|payment| !payment.goes_on())
                .filter_map(EmployeePayment::deduction)
                .filter(|deduction| deduction.salary_id == salary.id())
                .map(|deduction| deduction.amount)
                .sum();
            Some(salary.with_lines(salary.gross())?.1 - ordinary)
        } else {
            None
        };
        salaries.push(CarrySalary {
            id: salary.id(),
            month: salary.reference_month(),
            left,
        });
    }
    let first_month = history
        .first_launched
        .into_iter()
        .chain(scheduled.iter().map(|salary| salary.reference_month()))
        .min();
    let advances: Vec<&EmployeePayment> = payments
        .iter()
        .filter(|payment| payment.goes_on())
        .collect();
    let counted: Vec<CarryAdvance> = advances
        .iter()
        .map(|advance| CarryAdvance {
            month: advance.reference_month(),
            amount: advance.amount(),
            stopped: first_month.is_none_or(|first| advance.reference_month() < first)
                || stopping_month(advance, &payments).is_some(),
            taken: advance.takes().collect(),
        })
        .collect();
    for (salary, open) in scheduled.iter().zip(&salaries) {
        let held: i64 = counted
            .iter()
            .filter(|advance| advance.stopped)
            .flat_map(|advance| &advance.taken)
            .filter(|take| take.salary_id == salary.id())
            .map(|take| take.amount)
            .sum();
        if let Some(left) = open.left
            && held > 0
            && held >= left
        {
            return Err(no_room(actor, salary, held - left + 1));
        }
    }
    let takes = carry(&salaries, &counted);
    let own_month: HashMap<Uuid, Deduction> = advances
        .iter()
        .zip(&takes)
        .filter_map(|(advance, takes)| {
            let own = takes.iter().find(|take| {
                salaries.iter().any(|salary| {
                    salary.id == take.salary_id && salary.month == advance.reference_month()
                })
            })?;
            Some((advance.id(), *own))
        })
        .collect();

    let mut before = parts_by_salary(
        history
            .registered
            .iter()
            .filter(|payment| payment.goes_on())
            .map(|advance| (advance.id(), advance.takes().collect())),
    );
    let mut after = parts_by_salary(
        advances
            .iter()
            .zip(&takes)
            .map(|(advance, takes)| (advance.id(), takes.clone())),
    );
    let mut change = AdvanceCarryChange {
        company_id,
        employee_id,
        payments: versions(
            history
                .registered
                .iter()
                .map(|payment| (payment.id(), payment.version())),
        ),
        titles: versions(
            stored_titles
                .iter()
                .map(|title| (title.id(), title.version())),
        ),
        parts: canceled
            .iter()
            .filter(|payment| payment.is_scheduled_salary())
            .map(|salary| (salary.id(), Vec::new()))
            .collect(),
    };
    let mut written_payments = Vec::new();
    let mut written_titles = Vec::new();
    for (salary, counted) in scheduled.iter().zip(&salaries) {
        if counted.left.is_none()
            && before.contains_key(&salary.id())
            && changes
                .employee_payments
                .iter()
                .any(|change| change.entity().id() == salary.id())
            && let Some((_, touches)) = unpaid.get(&salary.id())
        {
            changes.periods.extend(touches.iter().copied());
        }
        let (Some(left), Some((title, touches))) = (counted.left, unpaid.get(&salary.id())) else {
            continue;
        };
        let before = before.remove(&salary.id()).unwrap_or_default();
        let after = after.remove(&salary.id()).unwrap_or_default();
        let amount = left - after.values().sum::<i64>();
        if !carries || (amount == salary.amount() && before == after) {
            continue;
        }
        let mut paid = (*salary).clone();
        paid.leave(amount);
        let mut title = (*title).clone();
        title.change_scheduled_salary_amount(amount)?;
        changes.periods.extend(touches.iter().copied());
        tell_amount(actor, changes, salary, &paid, title.id(), after.keys());
        change.parts.push((
            salary.id(),
            after
                .into_iter()
                .filter(|(advance_id, _)| {
                    own_month
                        .get(advance_id)
                        .is_none_or(|own| own.salary_id != salary.id())
                })
                .collect(),
        ));
        written_payments.push(paid);
        written_titles.push(title);
    }
    for advance in &advances {
        let own = own_month.get(&advance.id()).copied();
        if own != advance.deduction() {
            written_payments.push((*advance).clone().taken_by(own));
        }
    }
    for advance in canceled.iter().filter(|payment| payment.goes_on()) {
        for take in advance.takes() {
            let Some((_, touches)) = unpaid.get(&take.salary_id) else {
                continue;
            };
            changes.periods.extend(touches.iter().copied());
            if advance.deduction() == Some(take) {
                written_payments.push(advance.clone().taken_by(None));
            }
        }
    }
    for payment in written_payments {
        let id = payment.id();
        put(&mut changes.employee_payments, payment, |other| {
            other.id() == id
        });
    }
    for title in written_titles {
        let id = title.id();
        put(&mut changes.titles, title, |other| other.id() == id);
    }
    changes.advance_carry = Some(change);
    Ok(())
}

/// The first month of a Salário typed by hand after the advance, of its month or a later one: from it
/// on no salary takes more of the advance than it had.
pub fn stopping_month(
    advance: &EmployeePayment,
    payments: &[EmployeePayment],
) -> Option<NaiveDate> {
    payments
        .iter()
        .filter(|payment| {
            payment.kind() == EmployeePaymentKind::Salary
                && !payment.is_scheduled_salary()
                && !payment.is_canceled()
                && payment.reference_month() >= advance.reference_month()
                && (payment.created_at(), payment.id()) > (advance.created_at(), advance.id())
        })
        .map(EmployeePayment::reference_month)
        .min()
}

/// What a stopped advance took off a salary would leave it for good, because no other month takes it:
/// the change passes by `excess` what fits beside it.
fn no_room(actor: &Actor, salary: &EmployeePayment, excess: i64) -> UseCaseError {
    let month = format_month(salary.reference_month());
    let why = "tem vale que não passa para outro mês";
    let deducted: i64 = salary
        .lines()
        .iter()
        .filter(|line| line.kind() == SalaryLineKind::Deduct)
        .map(SalaryLine::amount)
        .sum();
    if !actor.has("employee_payment:read") {
        return rule(
            DEDUCTIONS_EXCEED,
            &format!("O salário de {month} já {why}, e esta mudança não cabe nele."),
        );
    }
    if deducted < excess {
        return rule(
            DEDUCTIONS_EXCEED,
            &format!(
                "O salário de {month} já {why}. Com esta mudança, os vales e os descontos passam em {} do que cabe nele, e nada foi salvo. Acerte esse valor à mão com o funcionário.",
                brl(excess)
            ),
        );
    }
    rule(
        DEDUCTIONS_EXCEED,
        &format!(
            "O salário de {month} já {why}. Os descontos passam em {} do que cabe: além do vale, cabem até {}.",
            brl(excess),
            brl(deducted - excess)
        ),
    )
}

/// A payment of the act, as `changes` leaves it.
pub fn saved(changes: &Changes, payment: EmployeePayment) -> EmployeePayment {
    changes
        .employee_payments
        .iter()
        .map(Stored::entity)
        .find(|stored| stored.id() == payment.id())
        .cloned()
        .unwrap_or(payment)
}

fn versions(rows: impl Iterator<Item = (Uuid, i64)>) -> Vec<(Uuid, i64)> {
    let mut rows: Vec<(Uuid, i64)> = rows.collect();
    rows.sort();
    rows
}

/// By salary, what it takes of each advance.
fn parts_by_salary(
    advances: impl Iterator<Item = (Uuid, Vec<Deduction>)>,
) -> HashMap<Uuid, BTreeMap<Uuid, i64>> {
    let mut parts: HashMap<Uuid, BTreeMap<Uuid, i64>> = HashMap::new();
    for (advance_id, takes) in advances {
        for take in takes {
            parts
                .entry(take.salary_id)
                .or_default()
                .insert(advance_id, take.amount);
        }
    }
    parts
}

fn put<T>(changes: &mut Vec<Stored<T>>, entity: T, same: impl Fn(&T) -> bool) {
    match changes.iter_mut().find(|change| same(change.entity())) {
        Some(Stored::New(stored) | Stored::Changed(stored)) => *stored = entity,
        None => changes.push(Stored::Changed(entity)),
    }
}

/// The act's own record of the salary says the final amount; a salary it only reached through an
/// advance gets its own record.
fn tell_amount<'a>(
    actor: &Actor,
    changes: &mut Changes,
    before: &EmployeePayment,
    paid: &EmployeePayment,
    title_id: Uuid,
    advance_ids: impl Iterator<Item = &'a Uuid>,
) {
    let told = changes
        .actions
        .iter_mut()
        .filter(|action| action.entity_id == paid.id())
        .find_map(|action| {
            let after = action.after.as_mut()?;
            after.get("amount")?;
            Some((after, &mut action.personal_fields))
        });
    if let Some((after, personal)) = told {
        after["amount"] = json!(paid.amount());
        after["gross_amount"] = json!(paid.gross());
        if !personal.iter().any(|field| field == "/gross_amount") {
            personal.push("/gross_amount".to_string());
        }
        return;
    }
    changes.actions.push(
        ActionPerformed::new(
            actor,
            "finance.employee_payment.salary_amount_change",
            "employee_payment",
            paid.id(),
        )
        .before(json!({ "amount": before.amount(), "gross_amount": before.gross() }))
        .after(json!({
            "amount": paid.amount(),
            "gross_amount": paid.gross(),
            "title_id": title_id,
            "advance_ids": advance_ids.collect::<Vec<_>>(),
        }))
        .personal_fields(["/amount", "/gross_amount"])
        .read_permission("employee_payment:read")
        .subject_ids([paid.employee_id()]),
    );
}
