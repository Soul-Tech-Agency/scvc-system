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
