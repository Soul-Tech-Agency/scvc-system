use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::{PlannedMonth, SalaryTerms};

/// The life of one launched month in `staff.salary_launches` (ADR 0015, Decisions 1, 6).
///
/// `Requested` → `Launched` | `Rejected` (finance's answer); `Rejected` → `Requested`
/// (retry); `Launched` → `Withdrawing` → `Withdrawn` | `Kept` (termination or removal,
/// then finance's answer). Every status but `Withdrawn` holds the month's key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SalaryLaunchStatus {
    Requested,
    Launched,
    Rejected,
    Withdrawing,
    Withdrawn,
    Kept,
}

impl SalaryLaunchStatus {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "requested" => Ok(Self::Requested),
            "launched" => Ok(Self::Launched),
            "rejected" => Ok(Self::Rejected),
            "withdrawing" => Ok(Self::Withdrawing),
            "withdrawn" => Ok(Self::Withdrawn),
            "kept" => Ok(Self::Kept),
            _ => Err(DomainError::Invalid {
                field: "status",
                message: "Situação do lançamento inválida.".to_string(),
            }),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Launched => "launched",
            Self::Rejected => "rejected",
            Self::Withdrawing => "withdrawing",
            Self::Withdrawn => "withdrawn",
            Self::Kept => "kept",
        }
    }

    /// A purge waits for these (E1-M2): finance may still hold an open payable. The SQL
    /// of the purge and of the ledger summary repeats this list as literals (E1-L3).
    #[cfg(test)]
    pub fn blocks_purge(self) -> bool {
        matches!(self, Self::Requested | Self::Launched | Self::Withdrawing)
    }
}

/// The rejection code finance answers when a registered manual Salário of the month exists.
pub const PAID_BY_HAND: &str = "paid_by_hand";
/// The code finance answers while the reference month is closed.
pub const PERIOD_CLOSED: &str = "period_closed";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithdrawalReason {
    Terminated,
    Removed,
    Stopped,
}

impl WithdrawalReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Terminated => "terminated",
            Self::Removed => "removed",
            Self::Stopped => "stopped",
        }
    }
}

/// The month waits for finance to cancel the salary of another record of the same person.
pub const WAITING_CANCELLATION: &str = "waiting_cancellation";
/// Another salary of the person in the month has a payment: launching this one would pay twice.
pub const ANOTHER_SALARY_PAID: &str = "another_salary_paid";
/// Finance has the month's salary of another record of the person, open or paid, and nobody asked
/// to cancel it: this one is never asked by itself while it is there. Finance refuses with the
/// same code when both were asked.
pub const OTHER_RECORD_SALARY: &str = "other_record_salary";

/// What a withdrawal did to a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Withdrawal {
    /// Nothing to do: already withdrawing, withdrawn or kept, or already pending.
    None,
    /// `Launched` → `Withdrawing`: ask finance to cancel the payable.
    Started,
    /// `Requested`: finance hasn't answered; the answer decides (Decision 6).
    Pending,
    /// `Rejected` → `Withdrawn`: there is no payable.
    Done,
}

/// What a `ScheduledSalaryRegistered` did to a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registration {
    Ignored,
    Launched,
    /// The withdrawal asked meanwhile starts now.
    Withdrawing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalaryLaunch {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    due_month: Month,
    reference_month: Month,
    amount: i64,
    due_on: NaiveDate,
    category_id: Uuid,
    status: SalaryLaunchStatus,
    rejection_code: Option<String>,
    employee_payment_id: Option<Uuid>,
    title_id: Option<Uuid>,
    attempts: i32,
    last_requested_at: DateTime<Utc>,
    withdrawal_requested_at: Option<DateTime<Utc>>,
    /// A raise asked to finance and not answered yet (#74 S3): the amount the payable will
    /// have, and the id of the request that its answer must carry.
    pending_amount: Option<i64>,
    amount_change_id: Option<Uuid>,
    /// The days of the reference month it pays; `None` on a month launched before the
    /// proportional admission month, which keeps the full amount (FOL F2).
    worked_days: Option<i16>,
    /// The recounted days, which become `worked_days` only with the amount that pays them
    /// (FOL F2).
    pending_worked_days: Option<i16>,
    /// What the salary gives for a month whose amount was edited by hand; a raise updates it
    /// and leaves the amount. `None`: not edited (FOL F2).
    scheduled_amount: Option<i64>,
    /// The withdrawal came from a member's stop (FOL F7).
    stopped: bool,
    version: i64,
    created_at: DateTime<Utc>,
}

pub struct SalaryLaunchRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub due_month: NaiveDate,
    pub reference_month: NaiveDate,
    pub amount: i64,
    pub due_on: NaiveDate,
    pub category_id: Uuid,
    pub status: String,
    pub rejection_code: Option<String>,
    pub employee_payment_id: Option<Uuid>,
    pub title_id: Option<Uuid>,
    pub attempts: i32,
    pub last_requested_at: DateTime<Utc>,
    pub withdrawal_requested_at: Option<DateTime<Utc>>,
    pub pending_amount: Option<i64>,
    pub amount_change_id: Option<Uuid>,
    pub worked_days: Option<i16>,
    pub pending_worked_days: Option<i16>,
    pub scheduled_amount: Option<i64>,
    pub stopped: bool,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

fn corrupt(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "salary_launch",
        message: message.to_string(),
    }
}

pub fn launch_pending() -> DomainError {
    DomainError::Rule {
        code: "salary_launch_pending",
        message: "Os meses ainda estão sendo lançados. Tente de novo em instantes.".to_string(),
    }
}

pub fn launch_not_editable() -> DomainError {
    DomainError::Rule {
        code: "salary_launch_not_editable",
        message: "O valor deste mês não pode mais ser alterado: ele foi cancelado ou não está em Contas a pagar.".to_string(),
    }
}

impl SalaryLaunch {
    pub fn new(
        company_id: Uuid,
        employee_id: Uuid,
        terms: &SalaryTerms,
        planned: PlannedMonth,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            employee_id,
            due_month: planned.due_month,
            reference_month: planned.reference_month,
            amount: terms.amount(),
            due_on: planned.due_on,
            category_id: terms.category_id(),
            status: SalaryLaunchStatus::Requested,
            rejection_code: None,
            employee_payment_id: None,
            title_id: None,
            attempts: 1,
            last_requested_at: now,
            withdrawal_requested_at: None,
            pending_amount: None,
            amount_change_id: None,
            worked_days: None,
            pending_worked_days: None,
            scheduled_amount: None,
            stopped: false,
            version: 1,
            created_at: now,
        }
    }

    pub fn restore(record: SalaryLaunchRecord) -> Result<Self, DomainError> {
        let status = SalaryLaunchStatus::parse(&record.status)?;
        if Month::of(record.due_on).first_day() != record.due_month {
            return Err(corrupt("due_month is not the month of due_on"));
        }
        if status == SalaryLaunchStatus::Rejected && record.rejection_code.is_none() {
            return Err(corrupt("a rejected launch has no code"));
        }
        if record.pending_amount.is_some() != record.amount_change_id.is_some() {
            return Err(corrupt("a pending amount and its change id go together"));
        }
        if record.employee_payment_id.is_some() != record.title_id.is_some() {
            return Err(corrupt("payment and title ids go together"));
        }
        if matches!(
            status,
            SalaryLaunchStatus::Launched
                | SalaryLaunchStatus::Withdrawing
                | SalaryLaunchStatus::Kept
        ) && record.employee_payment_id.is_none()
        {
            return Err(corrupt("a launched month has a payment"));
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            employee_id: record.employee_id,
            due_month: Month::restore(record.due_month)?,
            reference_month: Month::restore(record.reference_month)?,
            amount: record.amount,
            due_on: record.due_on,
            category_id: record.category_id,
            status,
            rejection_code: record.rejection_code,
            employee_payment_id: record.employee_payment_id,
            title_id: record.title_id,
            attempts: record.attempts,
            last_requested_at: record.last_requested_at,
            withdrawal_requested_at: record.withdrawal_requested_at,
            pending_amount: record.pending_amount,
            amount_change_id: record.amount_change_id,
            worked_days: record.worked_days,
            pending_worked_days: record.pending_worked_days,
            scheduled_amount: record.scheduled_amount,
            stopped: record.stopped,
            version: record.version,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn employee_id(&self) -> Uuid {
        self.employee_id
    }

    pub fn due_month(&self) -> Month {
        self.due_month
    }

    pub fn reference_month(&self) -> Month {
        self.reference_month
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn due_on(&self) -> NaiveDate {
        self.due_on
    }

    pub fn category_id(&self) -> Uuid {
        self.category_id
    }

    pub fn status(&self) -> SalaryLaunchStatus {
        self.status
    }

    pub fn rejection_code(&self) -> Option<&str> {
        self.rejection_code.as_deref()
    }

    pub fn employee_payment_id(&self) -> Option<Uuid> {
        self.employee_payment_id
    }

    pub fn title_id(&self) -> Option<Uuid> {
        self.title_id
    }

    pub fn attempts(&self) -> i32 {
        self.attempts
    }

    pub fn last_requested_at(&self) -> DateTime<Utc> {
        self.last_requested_at
    }

    pub fn pending_amount(&self) -> Option<i64> {
        self.pending_amount
    }

    pub fn amount_change_id(&self) -> Option<Uuid> {
        self.amount_change_id
    }

    pub fn worked_days(&self) -> Option<i16> {
        self.worked_days
    }

    /// The launch paying `days` of its reference month.
    pub fn paying_days(self, days: i16) -> Self {
        Self {
            worked_days: Some(days),
            ..self
        }
    }

    pub fn pending_worked_days(&self) -> Option<i16> {
        self.pending_worked_days
    }

    /// The days the next amount of the month pays: the recounted ones, else the current.
    pub fn days_to_pay(&self) -> Option<i16> {
        self.pending_worked_days.or(self.worked_days)
    }

    /// The admission or the termination changed the days: they wait for the new amount.
    /// `false` when they are the same, on a month launched before they were kept, or on one
    /// whose amount can't change anymore.
    pub fn recount_days(&mut self, days: i16) -> bool {
        if !matches!(
            self.status,
            SalaryLaunchStatus::Requested
                | SalaryLaunchStatus::Launched
                | SalaryLaunchStatus::Rejected
        ) || self.days_to_pay().is_none_or(|current| current == days)
        {
            return false;
        }
        self.pending_worked_days = Some(days);
        true
    }

    fn take_pending_days(&mut self) {
        self.worked_days = self.days_to_pay();
        self.pending_worked_days = None;
    }

    /// A month launched before the days were kept.
    #[cfg(test)]
    pub fn without_days(&mut self) {
        self.worked_days = None;
    }

    pub fn scheduled_amount(&self) -> Option<i64> {
        self.scheduled_amount
    }

    /// Edits the amount by hand: finance is asked to change it, and `scheduled` keeps what the
    /// salary gives. Only a `launched` month with no change waiting for finance.
    pub fn edit_amount(
        &mut self,
        amount: i64,
        scheduled: i64,
        change_id: Uuid,
    ) -> Result<(), DomainError> {
        if self.status == SalaryLaunchStatus::Requested
            || (self.pending_amount.is_some() && !self.is_held())
        {
            return Err(launch_pending());
        }
        if self.status != SalaryLaunchStatus::Launched {
            return Err(launch_not_editable());
        }
        if !self.request_amount_change(amount, change_id) {
            return Err(DomainError::Invalid {
                field: "amount",
                message: "O valor informado já é o valor deste mês.".to_string(),
            });
        }
        self.scheduled_amount = Some(scheduled);
        Ok(())
    }

    /// The salary now gives `amount` for an edited month, which keeps its own. `false` on a
    /// month that isn't edited.
    pub fn reschedule(&mut self, amount: i64) -> bool {
        if self.scheduled_amount.is_none() {
            return false;
        }
        self.scheduled_amount = Some(amount);
        self.take_pending_days();
        if self.pending_amount.is_none() {
            self.forget_matching_edit();
        }
        true
    }

    fn forget_matching_edit(&mut self) {
        if self.scheduled_amount == Some(self.amount) {
            self.scheduled_amount = None;
        }
    }

    pub fn withdrawal_requested_at(&self) -> Option<DateTime<Utc>> {
        self.withdrawal_requested_at
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    /// After a write, in the fake store (E1-M1: every write bumps the version).
    #[cfg(test)]
    pub fn mark_saved(&mut self) {
        self.version += 1;
    }

    pub fn holds_the_month(&self) -> bool {
        self.status != SalaryLaunchStatus::Withdrawn
    }

    pub fn awaits_withdrawal(&self) -> bool {
        self.status == SalaryLaunchStatus::Requested && self.withdrawal_requested_at.is_some()
    }

    /// Asked to be withdrawn, and finance hasn't confirmed: it may still be paid.
    pub fn withdrawal_unanswered(&self) -> bool {
        self.status == SalaryLaunchStatus::Withdrawing || self.awaits_withdrawal()
    }

    /// Held by a salary of another record that finance may still cancel.
    pub fn waits_for_cancellation(&self) -> bool {
        self.status == SalaryLaunchStatus::Rejected
            && matches!(
                self.rejection_code.as_deref(),
                Some(WAITING_CANCELLATION | OTHER_RECORD_SALARY)
            )
    }

    /// Finance isn't asked for this month because of another record of the person; `code` says
    /// why. `false` when it already says so.
    pub fn hold(&mut self, code: &str) -> bool {
        if self.status == SalaryLaunchStatus::Rejected
            && self.rejection_code.as_deref() == Some(code)
        {
            return false;
        }
        self.status = SalaryLaunchStatus::Rejected;
        self.rejection_code = Some(code.to_string());
        true
    }

    /// Stop this month (termination after it, or removal).
    pub fn withdraw(&mut self, now: DateTime<Utc>) -> Withdrawal {
        match self.status {
            SalaryLaunchStatus::Launched => {
                self.rejection_code = None;
                self.status = SalaryLaunchStatus::Withdrawing;
                self.withdrawal_requested_at = Some(now);
                Withdrawal::Started
            }
            SalaryLaunchStatus::Requested if self.withdrawal_requested_at.is_none() => {
                self.withdrawal_requested_at = Some(now);
                Withdrawal::Pending
            }
            SalaryLaunchStatus::Rejected => {
                self.status = SalaryLaunchStatus::Withdrawn;
                self.withdrawal_requested_at = Some(now);
                Withdrawal::Done
            }
            _ => Withdrawal::None,
        }
    }

    /// Stop this month because a member stopped the launches (FOL F7).
    pub fn stop(&mut self, now: DateTime<Utc>) -> Withdrawal {
        let outcome = self.withdraw(now);
        if outcome != Withdrawal::None {
            self.stopped = true;
        }
        outcome
    }

    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// A termination or a stop undone before finance answered, or while a closed month refuses
    /// the withdrawal: the month stays, with its amount. A new amount still pending stays held,
    /// so the daily job asks it again.
    pub fn keep_requested(&mut self) -> bool {
        if self.status == SalaryLaunchStatus::Withdrawing && self.is_held() {
            self.status = SalaryLaunchStatus::Launched;
            if self.pending_amount.is_none() {
                self.rejection_code = None;
            }
        } else if !self.awaits_withdrawal() {
            return false;
        }
        self.withdrawal_requested_at = None;
        self.stopped = false;
        true
    }

    /// Ask again: a `Rejected` month with the current terms (Decision 4), or a month
    /// still `Requested` with the same content (E1-L4). `false` for any other status.
    pub fn request_again(
        &mut self,
        terms: &SalaryTerms,
        due_on: NaiveDate,
        now: DateTime<Utc>,
    ) -> bool {
        match self.status {
            SalaryLaunchStatus::Rejected => {
                self.status = SalaryLaunchStatus::Requested;
                self.amount = terms.amount();
                self.take_pending_days();
                self.category_id = terms.category_id();
                self.due_on = due_on;
            }
            SalaryLaunchStatus::Requested => {}
            _ => return false,
        }
        self.attempts += 1;
        self.last_requested_at = now;
        true
    }

    /// Re-send a month still `requested` with the same content (E1-L4), whatever the
    /// employee's state: removed, terminated, without terms. A month `withdrawing` has its
    /// withdrawal sent again instead.
    pub fn resend(&mut self, now: DateTime<Utc>) -> bool {
        if !matches!(
            self.status,
            SalaryLaunchStatus::Requested | SalaryLaunchStatus::Withdrawing
        ) {
            return false;
        }
        self.attempts += 1;
        self.last_requested_at = now;
        true
    }

    pub fn registered(&mut self, employee_payment_id: Uuid, title_id: Uuid) -> Registration {
        if self.status != SalaryLaunchStatus::Requested {
            return Registration::Ignored;
        }
        self.employee_payment_id = Some(employee_payment_id);
        self.title_id = Some(title_id);
        if self.withdrawal_requested_at.is_some() {
            self.status = SalaryLaunchStatus::Withdrawing;
            Registration::Withdrawing
        } else {
            self.status = SalaryLaunchStatus::Launched;
            Registration::Launched
        }
    }

    /// `true` when the row changed; a month awaiting its withdrawal ends `Withdrawn`.
    ///
    /// Ignored unless the row is `requested`, and when the refusal was answered before
    /// the row was last asked (a late copy of an earlier attempt's answer, CR L1): the
    /// current attempt gets its own answer.
    pub fn rejected(&mut self, code: &str, answered_at: DateTime<Utc>) -> bool {
        if self.status != SalaryLaunchStatus::Requested || answered_at < self.last_requested_at {
            return false;
        }
        self.rejection_code = Some(code.to_string());
        if code == PAID_BY_HAND {
            // Finance would register a second Salário next to the manual one: the month is
            // withdrawn, never retried, and says why (`withdrawn` without a withdrawal).
            self.withdrawal_requested_at = None;
            self.status = SalaryLaunchStatus::Withdrawn;
            return true;
        }
        self.status = if self.withdrawal_requested_at.is_some() {
            SalaryLaunchStatus::Withdrawn
        } else {
            SalaryLaunchStatus::Rejected
        };
        true
    }

    /// A raise from a start reference month asks finance to set this launched month's payment
    /// and payable to `amount`. Only a `launched` row changes; a second request replaces the
    /// first (its answer is then ignored by `change_id`). `false` when nothing needs asking.
    pub fn request_amount_change(&mut self, amount: i64, change_id: Uuid) -> bool {
        if self.status != SalaryLaunchStatus::Launched {
            return false;
        }
        if self.amount == amount && self.pending_amount.is_none() {
            self.take_pending_days();
            return false;
        }
        self.rejection_code = None;
        self.pending_amount = Some(amount);
        self.amount_change_id = Some(change_id);
        true
    }

    /// Finance set the new amount: it becomes the row's, when the answer is the pending
    /// change's. `true` when the row changed; a stale or repeated answer changes nothing.
    pub fn amount_changed(&mut self, change_id: Uuid) -> bool {
        match (self.amount_change_id, self.pending_amount) {
            (Some(id), Some(amount)) if id == change_id => {
                self.amount = amount;
                self.take_pending_days();
                self.rejection_code = None;
                self.pending_amount = None;
                self.amount_change_id = None;
                self.forget_matching_edit();
                true
            }
            _ => false,
        }
    }

    /// A stale answer (not the pending change's) reports `finance_amount`. The target is the
    /// pending amount, else the row's. When finance holds something else, the target is asked
    /// again under `change_id` (ADR 0015 Delta A.10); returns it. `None` when nothing is needed.
    pub fn resend_amount_change(&mut self, finance_amount: i64, change_id: Uuid) -> Option<i64> {
        if self.status != SalaryLaunchStatus::Launched {
            return None;
        }
        let target = self.pending_amount.unwrap_or(self.amount);
        if target == finance_amount {
            return None;
        }
        self.pending_amount = Some(target);
        self.amount_change_id = Some(change_id);
        Some(target)
    }

    /// Finance refused the change: the amount and the days stay, the pending change goes.
    pub fn amount_change_refused(&mut self, change_id: Uuid) -> bool {
        if self.amount_change_id == Some(change_id) {
            self.pending_amount = None;
            self.pending_worked_days = None;
            self.amount_change_id = None;
            self.forget_matching_edit();
            true
        } else {
            false
        }
    }

    /// Finance canceled this launch because the clerk registered a manual Salário of the
    /// same month (S1b, AC-35). `launched`, `withdrawing`, `kept` (finance kept the payable for its settlements, later
    /// reversed) or `requested` (the outbox does not
    /// order `Registered` before this event) become `withdrawn`, and a termination that was
    /// pending on the row is superseded: `withdrawal_requested_at` is cleared, which is what
    /// tells the list `replaced_by_manual` from `terminated`. `true` when the row changed.
    pub fn replaced_by_manual(&mut self) -> bool {
        match self.status {
            SalaryLaunchStatus::Launched
            | SalaryLaunchStatus::Withdrawing
            | SalaryLaunchStatus::Kept
            | SalaryLaunchStatus::Requested => {
                self.status = SalaryLaunchStatus::Withdrawn;
                self.withdrawal_requested_at = None;
                self.pending_amount = None;
                self.pending_worked_days = None;
                self.amount_change_id = None;
                true
            }
            _ => false,
        }
    }

    /// Why a `withdrawn` or withdrawing row stopped, as the list says it: `stopped` or
    /// `terminated` once a withdrawal was asked, `replaced_by_manual` for a withdrawn row nobody asked to
    /// withdraw (the S1b transitions are the only way there), none otherwise.
    pub fn cancel_reason(&self) -> Option<&'static str> {
        if self.withdrawal_requested_at.is_some() {
            Some(if self.stopped {
                "stopped"
            } else {
                "terminated"
            })
        } else if self.status == SalaryLaunchStatus::Withdrawn {
            Some("replaced_by_manual")
        } else {
            None
        }
    }

    #[cfg(test)]
    pub fn rejected_now(&mut self, code: &str) -> bool {
        self.rejected(code, Utc::now() + chrono::Duration::days(36_500))
    }

    /// Finance only cancels what was asked: a `launched` row here is a withdrawal undone while
    /// finance was taking it, and the next daily job launches the month again.
    pub fn canceled(&mut self) -> bool {
        if self.status == SalaryLaunchStatus::Launched {
            self.withdrawal_requested_at = Some(self.last_requested_at);
            self.status = SalaryLaunchStatus::Withdrawing;
        }
        self.finish_withdrawal(SalaryLaunchStatus::Withdrawn)
    }

    /// Finance kept the payable (it has settlements, AC-16).
    pub fn cancel_refused(&mut self) -> bool {
        self.finish_withdrawal(SalaryLaunchStatus::Kept)
    }

    /// A closed month refused the withdrawal or the new amount: it stays asked, and the daily
    /// job asks again until finance takes it. `false` when it was already held.
    pub fn hold_for_reopen(&mut self) -> bool {
        if self.is_held() {
            return false;
        }
        self.rejection_code = Some(PERIOD_CLOSED.to_string());
        self.is_held()
    }

    pub fn is_held(&self) -> bool {
        self.rejection_code.as_deref() == Some(PERIOD_CLOSED)
            && (self.status == SalaryLaunchStatus::Withdrawing
                || (self.status == SalaryLaunchStatus::Launched && self.pending_amount.is_some()))
    }

    fn finish_withdrawal(&mut self, status: SalaryLaunchStatus) -> bool {
        if self.status != SalaryLaunchStatus::Withdrawing {
            return false;
        }
        self.status = status;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::employment_kind::EmploymentKind;
    use crate::enterprise::value_objects::salary::{SalaryChange, planned_months, salary_window};

    fn terms(amount: i64) -> SalaryTerms {
        SalaryTerms::apply(
            EmploymentKind::Registered,
            None,
            &SalaryChange {
                amount: Some(Some(amount)),
                pay_day: None,
                category_id: Some(Some(Uuid::now_v7())),
            },
            true,
            Month::parse("2026-11").unwrap(),
        )
        .unwrap()
        .unwrap()
    }

    fn december() -> SalaryLaunch {
        let terms = terms(250_000);
        let planned = planned_months(
            terms.due_rule(),
            salary_window(
                terms.starts_month(),
                "2026-11-01".parse().unwrap(),
                None,
                "2026-11-04".parse().unwrap(),
            ),
        )
        .unwrap()[0];
        SalaryLaunch::new(Uuid::now_v7(), Uuid::now_v7(), &terms, planned, Utc::now())
    }

    fn launched() -> SalaryLaunch {
        let mut launch = december();
        launch.registered(Uuid::now_v7(), Uuid::now_v7());
        launch
    }

    #[test]
    fn an_edited_month_keeps_its_amount_and_follows_what_the_salary_gives() {
        let mut row = launched();
        let change = Uuid::now_v7();

        row.edit_amount(200_000, 250_000, change).unwrap();
        assert!(row.amount_changed(change));
        assert_eq!(
            (row.amount(), row.scheduled_amount()),
            (200_000, Some(250_000))
        );

        assert!(row.reschedule(270_000));
        assert_eq!(
            (row.amount(), row.scheduled_amount()),
            (200_000, Some(270_000))
        );
        assert_eq!(row.pending_amount(), None);

        let back = Uuid::now_v7();
        row.edit_amount(270_000, 270_000, back).unwrap();
        assert!(row.amount_changed(back));
        assert_eq!((row.amount(), row.scheduled_amount()), (270_000, None));
        assert!(!row.reschedule(300_000));
    }

    #[test]
    fn recounted_days_wait_for_the_amount_that_pays_them() {
        let days = |row: &SalaryLaunch| (row.worked_days(), row.pending_worked_days());
        let recounted = || {
            let mut row = launched().paying_days(11);
            let change = Uuid::now_v7();
            assert!(row.recount_days(15));
            assert!(row.request_amount_change(150_000, change));
            assert_eq!(days(&row), (Some(11), Some(15)));
            (row, change)
        };

        let (mut accepted, change) = recounted();
        assert!(!accepted.recount_days(15));
        assert!(accepted.amount_changed(change));
        assert_eq!(
            (accepted.amount(), days(&accepted)),
            (150_000, (Some(15), None))
        );

        let (mut refused, change) = recounted();
        assert!(refused.amount_change_refused(change));
        assert_eq!(
            (refused.amount(), days(&refused)),
            (250_000, (Some(11), None))
        );
        assert!(refused.recount_days(15), "asked again by a later save");

        let mut same_amount = launched().paying_days(11);
        same_amount.recount_days(15);
        assert!(!same_amount.request_amount_change(250_000, Uuid::now_v7()));
        assert_eq!(days(&same_amount), (Some(15), None));
    }

    #[test]
    fn an_edited_month_takes_the_recounted_days_with_what_the_salary_gives() {
        let mut row = launched().paying_days(11);
        let change = Uuid::now_v7();
        row.edit_amount(200_000, 250_000, change).unwrap();
        row.amount_changed(change);

        row.recount_days(15);
        assert!(row.reschedule(340_000));

        assert_eq!(
            (row.worked_days(), row.pending_worked_days()),
            (Some(15), None)
        );
        assert_eq!(
            (row.amount(), row.scheduled_amount()),
            (200_000, Some(340_000))
        );
    }

    #[test]
    fn a_month_whose_amount_cannot_change_is_not_recounted() {
        let mut kept = launched().paying_days(11);
        kept.withdraw(Utc::now());
        assert!(!kept.recount_days(15));
        kept.cancel_refused();
        assert!(!kept.recount_days(15));
        assert!(
            !launched().recount_days(15),
            "launched before the days were kept"
        );
    }

    #[test]
    fn a_refused_first_edit_leaves_the_month_as_not_edited() {
        let mut row = launched();
        let change = Uuid::now_v7();
        row.edit_amount(200_000, 250_000, change).unwrap();

        assert!(row.amount_change_refused(change));

        assert_eq!((row.amount(), row.scheduled_amount()), (250_000, None));
    }

    #[test]
    fn only_a_launched_month_with_no_change_waiting_is_edited() {
        let code = |result: Result<(), DomainError>| match result {
            Err(DomainError::Rule { code, .. }) => code,
            other => panic!("expected a rule, got {other:?}"),
        };
        let mut waiting = launched();
        waiting
            .edit_amount(200_000, 250_000, Uuid::now_v7())
            .unwrap();
        let mut withdrawing = launched();
        withdrawing.withdraw(Utc::now());

        assert_eq!(
            code(december().edit_amount(1, 2, Uuid::now_v7())),
            "salary_launch_pending"
        );
        assert_eq!(
            code(waiting.edit_amount(1, 2, Uuid::now_v7())),
            "salary_launch_pending"
        );
        assert_eq!(
            code(withdrawing.edit_amount(1, 2, Uuid::now_v7())),
            "salary_launch_not_editable"
        );
        assert!(matches!(
            launched().edit_amount(250_000, 250_000, Uuid::now_v7()),
            Err(DomainError::Invalid {
                field: "amount",
                ..
            })
        ));
    }

    /// ADR 0015 Delta A.2: `withdrawn` with no `withdrawal_requested_at` is reachable only
    /// through the two S1b transitions, which is what makes `replaced_by_manual` derivable.
    #[test]
    fn a_withdrawn_month_nobody_asked_to_withdraw_comes_only_from_a_manual_payment() {
        let now = Utc::now();
        let mut by_termination = launched();
        by_termination.withdraw(now);
        by_termination.canceled();
        let mut rejected_after_termination = december();
        rejected_after_termination.withdraw(now);
        rejected_after_termination.rejected_now("not_found");
        let mut rejected_withdrawn = december();
        rejected_withdrawn.rejected_now("not_found");
        rejected_withdrawn.withdraw(now);
        for row in [
            &by_termination,
            &rejected_after_termination,
            &rejected_withdrawn,
        ] {
            assert_eq!(row.status(), SalaryLaunchStatus::Withdrawn);
            assert_eq!(row.cancel_reason(), Some("terminated"));
        }

        let mut replaced_launched = launched();
        let mut replaced_withdrawing = launched();
        replaced_withdrawing.withdraw(now);
        let mut replaced_requested = december();
        replaced_requested.withdraw(now);
        let mut paid_by_hand = december();
        paid_by_hand.withdraw(now);
        assert!(paid_by_hand.rejected_now(PAID_BY_HAND));
        for row in [
            &mut replaced_launched,
            &mut replaced_withdrawing,
            &mut replaced_requested,
        ] {
            assert!(row.replaced_by_manual());
        }
        for row in [
            &replaced_launched,
            &replaced_withdrawing,
            &replaced_requested,
            &paid_by_hand,
        ] {
            assert_eq!(row.status(), SalaryLaunchStatus::Withdrawn);
            assert_eq!(
                row.withdrawal_requested_at(),
                None,
                "a pending termination is superseded"
            );
            assert_eq!(row.cancel_reason(), Some("replaced_by_manual"));
        }
        assert_eq!(launched().cancel_reason(), None);
    }

    #[test]
    fn a_paid_by_hand_refusal_withdraws_a_requested_month_for_good() {
        let mut row = december();

        assert!(row.rejected_now(PAID_BY_HAND));

        assert_eq!(row.status(), SalaryLaunchStatus::Withdrawn);
        assert!(!row.holds_the_month());
        assert!(!row.request_again(&terms(250_000), row.due_on(), Utc::now()));
    }

    #[test]
    fn a_replacement_changes_only_a_live_month_and_is_idempotent() {
        let mut row = launched();
        assert!(row.replaced_by_manual());
        assert!(!row.replaced_by_manual(), "withdrawn stays withdrawn");
        let mut rejected = december();
        rejected.rejected_now("not_found");
        assert!(!rejected.replaced_by_manual());
        assert_eq!(rejected.status(), SalaryLaunchStatus::Rejected);
    }

    #[test]
    fn a_new_month_is_requested_once_with_the_terms() {
        let launch = december();

        assert_eq!(launch.status(), SalaryLaunchStatus::Requested);
        assert_eq!(launch.amount(), 250_000);
        assert_eq!(launch.due_on(), "2026-12-05".parse::<NaiveDate>().unwrap());
        assert_eq!(launch.attempts(), 1);
        assert_eq!(launch.version(), 1);
        assert!(launch.holds_the_month());
    }

    #[test]
    fn a_registered_month_is_launched_then_withdrawn_or_kept() {
        let mut launch = december();
        let (payment, title) = (Uuid::now_v7(), Uuid::now_v7());

        assert_eq!(launch.registered(payment, title), Registration::Launched);
        assert_eq!(launch.registered(payment, title), Registration::Ignored);
        assert_eq!(launch.withdraw(Utc::now()), Withdrawal::Started);
        assert_eq!(launch.withdraw(Utc::now()), Withdrawal::None);
        let mut kept = launch.clone();
        assert!(launch.canceled());
        assert!(!launch.canceled());
        assert_eq!(launch.status(), SalaryLaunchStatus::Withdrawn);
        assert!(!launch.holds_the_month());
        assert!(kept.cancel_refused());
        assert_eq!(kept.status(), SalaryLaunchStatus::Kept);
        assert!(kept.holds_the_month());
    }

    #[test]
    fn a_withdrawal_asked_before_the_answer_is_decided_by_the_answer() {
        let mut registered = december();
        assert_eq!(registered.withdraw(Utc::now()), Withdrawal::Pending);
        assert_eq!(registered.withdraw(Utc::now()), Withdrawal::None);
        assert_eq!(
            registered.registered(Uuid::now_v7(), Uuid::now_v7()),
            Registration::Withdrawing
        );

        let mut rejected = december();
        rejected.withdraw(Utc::now());
        assert!(rejected.rejected_now("not_found"));
        assert_eq!(rejected.status(), SalaryLaunchStatus::Withdrawn);
        assert_eq!(rejected.rejection_code(), Some("not_found"));

        let mut undone = december();
        undone.withdraw(Utc::now());
        assert!(undone.keep_requested());
        assert_eq!(
            undone.registered(Uuid::now_v7(), Uuid::now_v7()),
            Registration::Launched
        );
    }

    #[test]
    fn a_held_withdrawal_undone_is_launched_again_and_a_pending_amount_stays_held() {
        let mut undone = launched();
        undone.stop(Utc::now());
        assert!(!undone.keep_requested(), "finance may be canceling it");
        assert!(undone.hold_for_reopen());

        assert!(undone.keep_requested());

        assert_eq!(undone.status(), SalaryLaunchStatus::Launched);
        assert_eq!(undone.rejection_code(), None);
        assert_eq!(undone.cancel_reason(), None);
        assert!(!undone.stopped());

        let mut raised = launched();
        assert!(raised.request_amount_change(270_000, Uuid::now_v7()));
        raised.withdraw(Utc::now());
        raised.hold_for_reopen();
        assert!(raised.keep_requested());
        assert_eq!(raised.status(), SalaryLaunchStatus::Launched);
        assert!(raised.is_held());
    }

    #[test]
    fn a_withdrawal_undone_too_late_ends_withdrawn() {
        let mut launch = launched();
        launch.withdraw(Utc::now());
        launch.hold_for_reopen();
        launch.keep_requested();

        assert!(launch.canceled());

        assert_eq!(launch.status(), SalaryLaunchStatus::Withdrawn);
        assert_eq!(launch.cancel_reason(), Some("terminated"));
    }

    #[test]
    fn a_rejected_month_is_asked_again_with_the_current_terms_and_keeps_its_code() {
        let mut launch = december();
        assert!(launch.rejected_now("category_kind_mismatch"));
        assert!(!launch.rejected_now("invalid"));
        let raised = terms(270_000);

        assert!(launch.request_again(&raised, launch.due_on(), Utc::now()));

        assert_eq!(launch.status(), SalaryLaunchStatus::Requested);
        assert_eq!(launch.amount(), 270_000);
        assert_eq!(launch.category_id(), raised.category_id());
        assert_eq!(launch.attempts(), 2);
        assert_eq!(launch.rejection_code(), Some("category_kind_mismatch"));
    }

    #[test]
    fn a_stuck_request_is_asked_again_unchanged_and_others_never() {
        let mut stuck = december();
        let amount = stuck.amount();
        assert!(stuck.request_again(&terms(999), stuck.due_on(), Utc::now()));
        assert_eq!(stuck.amount(), amount);
        assert_eq!(stuck.attempts(), 2);

        let mut launched = december();
        launched.registered(Uuid::now_v7(), Uuid::now_v7());
        assert!(!launched.request_again(&terms(1), launched.due_on(), Utc::now()));
    }

    #[test]
    fn a_rejected_month_withdrawn_frees_its_key_and_blocks_no_purge() {
        let mut launch = december();
        launch.rejected_now("not_found");
        assert!(!launch.status().blocks_purge());
        assert_eq!(launch.withdraw(Utc::now()), Withdrawal::Done);
        assert!(!launch.holds_the_month());
        assert!(SalaryLaunchStatus::Requested.blocks_purge());
        assert!(SalaryLaunchStatus::Launched.blocks_purge());
        assert!(SalaryLaunchStatus::Withdrawing.blocks_purge());
        assert!(!SalaryLaunchStatus::Kept.blocks_purge());
    }

    #[test]
    fn a_refusal_answered_before_the_last_request_is_ignored() {
        let mut launch = december();
        let asked = launch.last_requested_at();
        launch.rejected_now("not_found");
        let retried_at = asked + chrono::Duration::days(1);
        launch.request_again(&terms(1), launch.due_on(), retried_at);

        assert!(!launch.rejected("not_found", asked + chrono::Duration::hours(1)));
        assert_eq!(launch.status(), SalaryLaunchStatus::Requested);
        assert!(launch.rejected("not_found", retried_at));
        assert_eq!(launch.status(), SalaryLaunchStatus::Rejected);
    }

    #[test]
    fn statuses_round_trip() {
        for status in [
            SalaryLaunchStatus::Requested,
            SalaryLaunchStatus::Launched,
            SalaryLaunchStatus::Rejected,
            SalaryLaunchStatus::Withdrawing,
            SalaryLaunchStatus::Withdrawn,
            SalaryLaunchStatus::Kept,
        ] {
            assert_eq!(SalaryLaunchStatus::parse(status.as_str()).unwrap(), status);
        }
        assert!(SalaryLaunchStatus::parse("paid").is_err());
    }
}
