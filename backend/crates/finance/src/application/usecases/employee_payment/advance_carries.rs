//! #183: what the answers say of the advances that go on to other months. It only reads what
//! `advance_carry` wrote; without such an advance it is empty.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::advance_carry::stopping_month;
use crate::application::repositories::traits::employee_payment_repository::EmployeePaymentFilter;
use crate::application::usecases::Repositories;
use crate::application::usecases::period_lock::{closed_months, due_months};
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvancePart {
    pub salary_id: Uuid,
    pub month: NaiveDate,
    pub amount: i64,
    /// The salary has a payment, so it doesn't change.
    pub paid: bool,
    /// Nobody paid the salary, but its month, or the due one, is closed, so it doesn't change either.
    pub month_closed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvanceCarry {
    /// By month, the advance's own month too.
    pub deductions: Vec<AdvancePart>,
    /// What no salary took yet; 0 once it is canceled.
    pub waiting_amount: i64,
    /// The month of the Salário typed by hand that leaves `waiting_amount` out of every salary.
    pub stopped_by_month: Option<NaiveDate>,
}

impl AdvanceCarry {
    fn goes_on(&self) -> i64 {
        if self.stopped_by_month.is_some() {
            0
        } else {
            self.waiting_amount
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherMonthAdvance {
    pub advance_id: Uuid,
    pub month: NaiveDate,
    pub amount: i64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SalaryAdvances {
    pub from_other_months: Vec<OtherMonthAdvance>,
    /// What its advances still had after it, for the next salaries.
    pub left: i64,
    /// Of `left`, what no salary took yet.
    pub waiting: i64,
}

#[derive(Default)]
pub struct AdvanceCarries {
    /// By employee, every Salário and every advance that goes on, canceled ones too.
    employees: HashMap<Uuid, Vec<EmployeePayment>>,
    paid: HashSet<Uuid>,
    /// The automatic salaries nobody paid, with their months open.
    open: HashSet<Uuid>,
    /// Those nobody paid, with a closed month.
    closed: HashSet<Uuid>,
}

impl AdvanceCarries {
    pub async fn load(
        repositories: &Repositories,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<Self, UseCaseError> {
        let payments = repositories
            .employee_payments
            .carry_payments(company_id, employee_ids)
            .await?;
        if payments.is_empty() {
            return Ok(Self::default());
        }
        let salaries: HashMap<TitleOrigin, (Uuid, NaiveDate)> = payments
            .iter()
            .filter(|payment| payment.is_scheduled_salary() && !payment.is_canceled())
            .map(|salary| {
                (
                    TitleOrigin::EmployeePayment(salary.id()),
                    (salary.id(), salary.reference_month()),
                )
            })
            .collect();
        let origins: Vec<TitleOrigin> = salaries.keys().copied().collect();
        let titles = repositories.titles.by_origins(company_id, &origins).await?;
        let mut paid = HashSet::new();
        let mut unpaid: Vec<(Uuid, Vec<NaiveDate>)> = Vec::new();
        for title in &titles {
            let Some((id, month)) = salaries.get(&title.origin()) else {
                continue;
            };
            if title.has_settlements() {
                paid.insert(*id);
            } else {
                let mut months = vec![*month];
                months.extend(due_months(title).iter().map(|touch| touch.month));
                unpaid.push((*id, months));
            }
        }
        let months: Vec<NaiveDate> = unpaid
            .iter()
            .flat_map(|(_, months)| months.iter().copied())
            .collect();
        let closed = closed_months(repositories, company_id, &months).await?;
        let (kept, open): (Vec<_>, Vec<_>) = unpaid
            .into_iter()
            .partition(|(_, months)| months.iter().any(|month| closed.contains(month)));
        let mut employees: HashMap<Uuid, Vec<EmployeePayment>> = HashMap::new();
        for payment in payments {
            employees
                .entry(payment.employee_id())
                .or_default()
                .push(payment);
        }
        Ok(Self {
            employees,
            paid,
            open: open.into_iter().map(|(id, _)| id).collect(),
            closed: kept.into_iter().map(|(id, _)| id).collect(),
        })
    }

    /// `None` for an advance that stays in its own month.
    pub fn of_advance(&self, advance: &EmployeePayment) -> Option<AdvanceCarry> {
        if !advance.goes_on() {
            return None;
        }
        let payments = self.employees.get(&advance.employee_id())?;
        let first_launched = payments
            .iter()
            .filter(|payment| payment.is_scheduled_salary())
            .map(EmployeePayment::reference_month)
            .min()?;
        if advance.reference_month() < first_launched {
            return None;
        }
        let mut deductions: Vec<AdvancePart> = advance
            .takes()
            .filter_map(|take| {
                let salary = payments
                    .iter()
                    .find(|payment| payment.id() == take.salary_id && !payment.is_canceled())?;
                Some(AdvancePart {
                    salary_id: salary.id(),
                    month: salary.reference_month(),
                    amount: take.amount,
                    paid: self.paid.contains(&salary.id()),
                    month_closed: self.closed.contains(&salary.id()),
                })
            })
            .collect();
        deductions.sort_by_key(|part| (part.month, part.salary_id));
        let taken: i64 = deductions.iter().map(|part| part.amount).sum();
        let waiting_amount = if advance.is_canceled() {
            0
        } else {
            advance.amount() - taken
        };
        Some(AdvanceCarry {
            deductions,
            waiting_amount,
            stopped_by_month: (waiting_amount > 0)
                .then(|| stopping_month(advance, payments))
                .flatten(),
        })
    }

    /// Empty for what isn't a registered automatic salary.
    pub fn of_salary(&self, salary: &EmployeePayment) -> SalaryAdvances {
        let mut found = SalaryAdvances::default();
        if !salary.is_scheduled_salary() || salary.is_canceled() {
            return found;
        }
        for (advance, carry) in self.carries_of(salary.employee_id()) {
            let part = carry
                .deductions
                .iter()
                .find(|part| part.salary_id == salary.id());
            let own_month = advance.reference_month() == salary.reference_month();
            if part.is_none() && (!own_month || advance.is_canceled()) {
                continue;
            }
            let later: i64 = carry
                .deductions
                .iter()
                .filter(|part| !advance.is_canceled() && part.month > salary.reference_month())
                .map(|part| part.amount)
                .sum();
            found.left += later + carry.goes_on();
            found.waiting += carry.goes_on();
            if let Some(part) = part
                && !own_month
            {
                found.from_other_months.push(OtherMonthAdvance {
                    advance_id: advance.id(),
                    month: advance.reference_month(),
                    amount: part.amount,
                });
            }
        }
        found
            .from_other_months
            .sort_by_key(|other| (other.month, other.advance_id));
        found
    }

    /// What the advances of the filter still have for the next salaries.
    pub fn waiting(&self, filter: &EmployeePaymentFilter) -> i64 {
        self.employees
            .keys()
            .flat_map(|employee_id| self.carries_of(*employee_id))
            .filter(|(advance, _)| filter.matches(advance))
            .map(|(_, carry)| carry.goes_on())
            .sum()
    }

    /// The month's advances not taken off each automatic salary, with what an open one could still
    /// take of the advances that go on.
    pub async fn undeducted(
        &self,
        repositories: &Repositories,
        company_id: Uuid,
        payments: &[EmployeePayment],
    ) -> Result<HashMap<Uuid, i64>, UseCaseError> {
        let ids: Vec<Uuid> = payments.iter().map(EmployeePayment::id).collect();
        let mut undeducted = repositories
            .employee_payments
            .undeducted_advances(company_id, &ids)
            .await?;
        for salary in payments
            .iter()
            .filter(|payment| self.open.contains(&payment.id()))
        {
            let waiting: i64 = self
                .carries_of(salary.employee_id())
                .filter(|(advance, _)| advance.reference_month() <= salary.reference_month())
                .map(|(_, carry)| carry.goes_on())
                .sum();
            let own = undeducted.get(&salary.id()).copied().unwrap_or_default();
            let fits = waiting.min(salary.amount() - 1 - own);
            if fits > 0 {
                undeducted.insert(salary.id(), own + fits);
            }
        }
        Ok(undeducted)
    }

    fn carries_of(
        &self,
        employee_id: Uuid,
    ) -> impl Iterator<Item = (&EmployeePayment, AdvanceCarry)> + '_ {
        self.employees
            .get(&employee_id)
            .into_iter()
            .flatten()
            .filter_map(move |payment| Some((payment, self.of_advance(payment)?)))
    }
}
