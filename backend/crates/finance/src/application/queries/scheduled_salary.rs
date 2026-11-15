use chrono::NaiveDate;
use uuid::Uuid;

/// A payment `finance` created for one scheduled-salary launch (ADR 0015), with the
/// state of its payable, for `staff`'s salary-launch list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledSalaryPayment {
    /// The launch id (`origin_id` of the payment).
    pub launch_id: Uuid,
    pub payment_id: Uuid,
    /// `registered` or `canceled`.
    pub payment_status: String,
    /// The payable of the payment; `None` once it is removed.
    pub title_id: Option<Uuid>,
    /// `open`, `partial` or `settled`; `None` without a live payable.
    pub title_status: Option<String>,
    pub open_amount: Option<i64>,
    pub next_due_on: Option<NaiveDate>,
    pub overdue: Option<bool>,
}

/// A registered `Salary` payment of an employee (ADR 0015 C1-S3, AC-47), for `staff`'s list of
/// months paid at the old amount after a raise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaryPayment {
    /// First day of the reference month.
    pub reference_month: NaiveDate,
    /// `manual` or `scheduled_salary`.
    pub origin: String,
    /// Cents.
    pub amount: i64,
    /// Whether its payable has any live settlement (partial included).
    pub has_settlement: bool,
}
