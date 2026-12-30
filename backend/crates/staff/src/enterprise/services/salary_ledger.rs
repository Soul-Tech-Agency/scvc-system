//! The decisions on an employee's salary ledger (ADR 0015, Decisions 3, 4, 6; Errata 1, 2).
//! A domain service: pure, used by the repositories (CR L4).
//!
//! Pure: the repositories lock the employee row, then his ledger rows (`FOR UPDATE`),
//! call [`decide`] on that locked state, and write what it returns in the same
//! transaction (rows, events, audit). The fakes call the same function.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::{
    ActionPerformed, EmployeeSalaryLaunchAmountChanged, EmployeeSalaryLaunchRequested,
    EmployeeSalaryLaunchWithdrawn, EventEnvelope,
};
use shared_kernel::{Actor, DomainError};
use uuid::Uuid;

use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::salary_launch::{
    ANOTHER_SALARY_PAID, OTHER_RECORD_SALARY, PERIOD_CLOSED, Registration, SalaryLaunch,
    SalaryLaunchStatus, WAITING_CANCELLATION, Withdrawal, WithdrawalReason, launch_not_editable,
    launch_pending,
};
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::salary::SALARY_READ_PERMISSION as PAYMENT_READ;
use crate::enterprise::value_objects::salary::{
    PlannedMonth, REJECTED_RETRY_AFTER_HOURS, STUCK_REQUEST_AFTER_HOURS, SalaryTerms,
    admission_past_launch_message, first_due_month, last_due_month, older_than, planned_months,
    proportional, reference_month_for, salary_window, worked_days,
};
use crate::enterprise::value_objects::salary_history::SalaryHistory;
use crate::enterprise::value_objects::salary_stops::{SalaryStop, SalaryStops};

/// A raise of the salary from a reference month (#74 S3): the amount that was in force
/// before it, for the history, and the first reference month the new amount applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SalaryRaise {
    pub start: Month,
    pub previous_amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerCommand {
    /// After register, update or terminate: withdraw the months after the one that pays
    /// the termination month, keep those a termination undone brings back, launch the missing months
    /// of the window, and, when the terms changed, ask again the rejected ones.
    Reconcile {
        today: NaiveDate,
        retry_rejected: bool,
        paid: BTreeSet<Month>,
        /// The reference months whose salary has a payment, partial included: one edited by
        /// hand keeps its days, since finance isn't asked about it (FOL F2).
        with_payment: BTreeSet<Month>,
        /// The amount changed from a reference month: the history and the launched months
        /// from it on change (`None` for any other change).
        raise: Option<SalaryRaise>,
    },
    /// After remove: withdraw every month.
    Remove,
    /// The daily job: missing months, rejected ones (daily), stuck requests (E1-L4).
    /// `settled` holds the due months of the employee's launched rows whose payable finance
    /// reports settled in full: the job ensures the two months after each, as the
    /// `Settled` event does (AC-42, ADR 0015 Delta A.4).
    Job {
        today: NaiveDate,
        paid: BTreeSet<Month>,
        settled: BTreeSet<Month>,
    },
    /// Finance settled the launch's payable in full (ADR 0015 Change 1, S2): ensure the two
    /// due months after the launch's, within the cap of the current month + 2. `paid` holds
    /// the reference months of those candidates that finance already pays by hand.
    Settled {
        launch_id: Uuid,
        today: NaiveDate,
        paid: BTreeSet<Month>,
    },
    Registered {
        launch_id: Uuid,
        employee_payment_id: Uuid,
        title_id: Uuid,
    },
    Rejected {
        launch_id: Uuid,
        code: String,
    },
    /// Finance set a launched month's payment and payable to the pending amount (S3).
    AmountChanged {
        launch_id: Uuid,
        change_id: Uuid,
        /// The amount finance now holds for the launch.
        amount: i64,
    },
    /// Finance refused the amount change; the amount stays (S3).
    AmountChangeRefused {
        launch_id: Uuid,
        change_id: Uuid,
        code: String,
    },
    /// A member edited the amount of one launched month (FOL F2). The use case checked with
    /// finance that it has no settlement; finance checks it again on its own row.
    EditAmount {
        launch_id: Uuid,
        amount: i64,
        reason: String,
    },
    /// A member stopped the launches (FOL F7): the stopped months with no payment leave
    /// Contas a pagar. `with_payment` as in `Reconcile`.
    Stop {
        stop: SalaryStop,
        with_payment: BTreeSet<Month>,
    },
    /// A member resumed the launches from the reference month `first` on (FOL F7).
    Resume {
        first: Month,
        today: NaiveDate,
        paid: BTreeSet<Month>,
    },
    Canceled {
        launch_id: Uuid,
    },
    /// Finance canceled the launch because a manual Salário of the month was registered
    /// (S1b, AC-35).
    ReplacedByManual {
        launch_id: Uuid,
    },
    CancelRefused {
        launch_id: Uuid,
        code: String,
    },
    /// Finance answered about another record of the person: ask for the months that waited for
    /// that cancellation, now that it was confirmed or refused.
    AskWaiting,
}

impl LedgerCommand {
    pub fn launch_id(&self) -> Option<Uuid> {
        match self {
            Self::Settled { launch_id, .. }
            | Self::Registered { launch_id, .. }
            | Self::Rejected { launch_id, .. }
            | Self::AmountChanged { launch_id, .. }
            | Self::AmountChangeRefused { launch_id, .. }
            | Self::Canceled { launch_id }
            | Self::ReplacedByManual { launch_id }
            | Self::CancelRefused { launch_id, .. } => Some(*launch_id),
            _ => None,
        }
    }
}

/// What to write, in the transaction that read the rows.
#[derive(Debug, Default)]
pub struct LedgerEffects {
    /// New rows (version 1): `requested`, or held because of another record of the person.
    pub inserted: Vec<SalaryLaunch>,
    /// Rows changed, with the version they were read at.
    pub changed: Vec<SalaryLaunch>,
    pub events: Vec<EventEnvelope>,
    pub actions: Vec<ActionPerformed>,
    /// Months whose withdrawal started with this change (the API's `canceled_months`).
    pub withdrawn_months: Vec<Month>,
    /// Rows asked again.
    pub retried: usize,
    /// Candidate months not launched because a registered manual `Salário` already
    /// holds their reference month (AC-33). No ledger row is written for them.
    pub skipped_paid: usize,
    /// The history after a raise, to replace the stored one (S3).
    pub history: Option<SalaryHistory>,
    /// The stops after a stop or a resume, to replace the stored ones (FOL F7).
    pub stops: Option<SalaryStops>,
    /// The reference months of the launched rows whose amount change was asked (S3).
    pub amount_changed_months: Vec<Month>,
    /// Months launched by the ensure after a settled month (`Settled` and the job's AC-42).
    pub ensured_on_settlement: usize,
    /// The days each launched reference month pays; `None` on one launched before they were
    /// kept, which pays the full amount.
    pub days_to_pay: BTreeMap<Month, Option<i16>>,
}

impl LedgerEffects {
    pub fn is_empty(&self) -> bool {
        self.inserted.is_empty() && self.changed.is_empty() && self.actions.is_empty()
    }

    /// The new rows asked to finance, without the held ones.
    pub fn launched(&self) -> Vec<SalaryLaunch> {
        self.inserted
            .iter()
            .filter(|row| row.status() == SalaryLaunchStatus::Requested)
            .cloned()
            .collect()
    }
}

struct Working<'a> {
    employee: &'a Employee,
    history: SalaryHistory,
    stops: SalaryStops,
    origin: &'a Actor,
    now: DateTime<Utc>,
    rows: Vec<(SalaryLaunch, bool)>,
    /// The reference months another record of the person holds, and the code that says why.
    held_elsewhere: BTreeMap<Month, &'static str>,
    effects: LedgerEffects,
    counted_beyond: BTreeSet<Month>,
}

/// The months this employee can't be launched because of the person's other records: a
/// withdrawal finance hasn't confirmed (a closed month refusing it is no confirmation), a
/// month it kept because it was paid, or one it holds as launched.
fn held_elsewhere(employee: &Employee, rows: &[SalaryLaunch]) -> BTreeMap<Month, &'static str> {
    let mut held = BTreeMap::new();
    for row in rows.iter().filter(|row| row.employee_id() != employee.id()) {
        let month = row.reference_month();
        if row.status() == SalaryLaunchStatus::Kept {
            held.insert(month, ANOTHER_SALARY_PAID);
        } else if row.withdrawal_unanswered() {
            if held.get(&month) != Some(&ANOTHER_SALARY_PAID) {
                held.insert(month, WAITING_CANCELLATION);
            }
        } else if row.status() == SalaryLaunchStatus::Launched {
            held.entry(month).or_insert(OTHER_RECORD_SALARY);
        }
    }
    held
}

/// `rows` are the employee's, and the launched, withdrawn-in-progress and kept ones of the
/// person's other records.
pub fn decide(
    employee: &Employee,
    rows: &[SalaryLaunch],
    history: &SalaryHistory,
    stops: &SalaryStops,
    command: &LedgerCommand,
    origin: &Actor,
    now: DateTime<Utc>,
) -> Result<LedgerEffects, DomainError> {
    let mut working = Working {
        employee,
        history: history.clone(),
        stops: stops.clone(),
        origin,
        now,
        rows: rows
            .iter()
            .filter(|row| row.employee_id() == employee.id())
            .map(|row| (row.clone(), false))
            .collect(),
        held_elsewhere: held_elsewhere(employee, rows),
        effects: LedgerEffects::default(),
        counted_beyond: BTreeSet::new(),
    };
    match command {
        LedgerCommand::Reconcile {
            today,
            retry_rejected,
            paid,
            with_payment,
            raise,
        } => working.reconcile(*today, *retry_rejected, paid, with_payment, raise.as_ref())?,
        LedgerCommand::Remove => working.withdraw_after(None, WithdrawalReason::Removed),
        LedgerCommand::Job {
            today,
            paid,
            settled,
        } => working.job(*today, paid, settled)?,
        LedgerCommand::Settled {
            launch_id,
            today,
            paid,
        } => working.settled(*launch_id, *today, paid)?,
        LedgerCommand::Registered {
            launch_id,
            employee_payment_id,
            title_id,
        } => working.registered(*launch_id, *employee_payment_id, *title_id),
        LedgerCommand::Rejected { launch_id, code } => {
            working.answer(*launch_id, |row| row.rejected(code, now), None);
        }
        LedgerCommand::AmountChanged {
            launch_id,
            change_id,
            amount,
        } => working.amount_changed(*launch_id, *change_id, *amount),
        LedgerCommand::AmountChangeRefused {
            launch_id,
            change_id,
            code,
        } => working.amount_change_refused(*launch_id, *change_id, code),
        LedgerCommand::EditAmount {
            launch_id,
            amount,
            reason,
        } => working.edit_amount(*launch_id, *amount, reason)?,
        LedgerCommand::Stop { stop, with_payment } => working.stop(stop, with_payment)?,
        LedgerCommand::Resume { first, today, paid } => working.resume(*first, *today, paid)?,
        LedgerCommand::Canceled { launch_id } => {
            working.answer(*launch_id, SalaryLaunch::canceled, Some(None));
        }
        LedgerCommand::ReplacedByManual { launch_id } => working.replaced_by_manual(*launch_id),
        LedgerCommand::CancelRefused { launch_id, code } => {
            working.answer(
                *launch_id,
                |row| {
                    if code == PERIOD_CLOSED {
                        row.status() == SalaryLaunchStatus::Withdrawing && row.hold_for_reopen()
                    } else {
                        row.cancel_refused()
                    }
                },
                Some(Some(code.as_str())),
            );
        }
        LedgerCommand::AskWaiting => {
            if let Some(terms) = working.terms() {
                working.ask_again(&terms, None, |row, _| row.waits_for_cancellation())?;
            }
        }
    }
    Ok(working.finish())
}

impl Working<'_> {
    fn finish(mut self) -> LedgerEffects {
        self.effects.days_to_pay = self
            .rows
            .iter()
            .filter(|(row, _)| row.holds_the_month())
            .map(|(row, _)| (row.reference_month(), row.days_to_pay()))
            .collect();
        self.effects.changed = self
            .rows
            .into_iter()
            .filter_map(|(row, dirty)| dirty.then_some(row))
            .collect();
        self.effects
    }

    fn terms(&self) -> Option<SalaryTerms> {
        self.employee
            .salary()
            .copied()
            .filter(|_| !self.employee.is_removed())
    }

    /// The last due month a termination keeps (the month that pays it).
    fn bound(&self) -> Option<Month> {
        self.employee.terminated_on().map(last_due_month)
    }

    fn within(&self, month: Month) -> bool {
        self.bound().is_none_or(|bound| month <= bound)
    }

    fn request(&mut self, row: &SalaryLaunch) {
        self.effects.events.push(EventEnvelope::new(
            self.origin,
            &EmployeeSalaryLaunchRequested {
                company_id: row.company_id(),
                launch_id: row.id(),
                partner_id: self.employee.partner_id(),
                reference_month: row.reference_month().first_day(),
                amount: row.amount(),
                due_on: row.due_on(),
                category_id: row.category_id(),
            },
        ));
    }

    fn withdrawal_event(&mut self, row: &SalaryLaunch, reason: WithdrawalReason) {
        self.effects.events.push(EventEnvelope::new(
            self.origin,
            &EmployeeSalaryLaunchWithdrawn {
                company_id: row.company_id(),
                launch_id: row.id(),
                reason: reason.as_str().to_string(),
            },
        ));
    }

    /// Withdraws every month after `after` (every month when `None`).
    fn withdraw_after(&mut self, after: Option<Month>, reason: WithdrawalReason) {
        let now = self.now;
        for index in 0..self.rows.len() {
            let row = &mut self.rows[index].0;
            if after.is_some_and(|bound| row.due_month() <= bound) {
                continue;
            }
            let outcome = row.withdraw(now);
            if outcome == Withdrawal::None {
                continue;
            }
            let row = row.clone();
            self.rows[index].1 = true;
            self.effects.withdrawn_months.push(row.due_month());
            if outcome == Withdrawal::Started {
                self.withdrawal_event(&row, reason);
            }
        }
    }

    /// The months whose withdrawal lost its reason stay. What the salary came to give while a
    /// closed month held one is asked now; an edited month keeps its amount.
    fn keep_requested(&mut self) {
        let mut kept = Vec::new();
        for index in 0..self.rows.len() {
            let month = self.rows[index].0.due_month();
            if self.within(month)
                && !self.stops.covers(self.rows[index].0.reference_month())
                && self.rows[index].0.keep_requested()
            {
                self.rows[index].1 = true;
                kept.push(index);
            }
        }
        self.ask_recounted(&kept);
    }

    fn reconcile(
        &mut self,
        today: NaiveDate,
        retry_rejected: bool,
        paid: &BTreeSet<Month>,
        with_payment: &BTreeSet<Month>,
        raise: Option<&SalaryRaise>,
    ) -> Result<(), DomainError> {
        let recounted = self.recount_days(with_payment)?;
        if let Some(raise) = raise {
            self.raise(raise)?;
        }
        self.ask_recounted(&recounted);
        if let Some(bound) = self.bound() {
            self.withdraw_after(Some(bound), WithdrawalReason::Terminated);
        }
        self.keep_requested();
        let Some(terms) = self.terms() else {
            return Ok(());
        };
        self.check_admission(&terms)?;
        if retry_rejected {
            self.ask_again(&terms, Some(paid), |row, _| {
                row.status() == SalaryLaunchStatus::Rejected
            })?;
        }
        self.schedule(&terms, today, paid)
    }

    /// The daily run. Stuck requests and withdrawals are re-sent for every employee, removed and long
    /// terminated ones included, so a withdrawal waiting on finance's answer always ends
    /// and a purge is never refused forever (DB L2, QA L-1). Refused months are asked
    /// again while the employee has terms, the month that pays the termination included,
    /// after the month turn too (QA L-2).
    fn job(
        &mut self,
        today: NaiveDate,
        paid: &BTreeSet<Month>,
        settled: &BTreeSet<Month>,
    ) -> Result<(), DomainError> {
        self.resend_stuck();
        self.resend_held();
        let Some(terms) = self.terms() else {
            return Ok(());
        };
        self.ask_again(&terms, Some(paid), |row, now| {
            row.status() == SalaryLaunchStatus::Rejected
                && older_than(row.last_requested_at(), now, REJECTED_RETRY_AFTER_HOURS)
        })?;
        self.schedule(&terms, today, paid)?;
        // AC-42: the same ensure as the `Settled` event, for the months already settled. A
        // lost or late event is healed here, and a month the event already launched is held.
        for month in settled {
            self.ensure_after(&terms, *month, today, paid)?;
        }
        Ok(())
    }

    fn resend_stuck(&mut self) {
        let now = self.now;
        for index in 0..self.rows.len() {
            let row = &self.rows[index].0;
            let stuck = match row.status() {
                SalaryLaunchStatus::Requested => {
                    older_than(row.last_requested_at(), now, STUCK_REQUEST_AFTER_HOURS)
                }
                SalaryLaunchStatus::Withdrawing => {
                    let asked_at = row
                        .withdrawal_requested_at()
                        .map_or(row.last_requested_at(), |at| {
                            at.max(row.last_requested_at())
                        });
                    row.rejection_code() != Some(PERIOD_CLOSED)
                        && older_than(asked_at, now, REJECTED_RETRY_AFTER_HOURS)
                }
                _ => false,
            };
            if !stuck || !self.rows[index].0.resend(now) {
                continue;
            }
            self.rows[index].1 = true;
            let row = self.rows[index].0.clone();
            if row.status() == SalaryLaunchStatus::Withdrawing {
                let reason = self.withdrawal_reason(&row);
                self.withdrawal_event(&row, reason);
            } else {
                self.request(&row);
            }
            self.effects.retried += 1;
        }
    }

    fn withdrawal_reason(&self, row: &SalaryLaunch) -> WithdrawalReason {
        if row.stopped() {
            WithdrawalReason::Stopped
        } else if self.employee.is_removed() {
            WithdrawalReason::Removed
        } else {
            WithdrawalReason::Terminated
        }
    }

    /// What a closed month refused is asked again, so it enters after the reopen.
    fn resend_held(&mut self) {
        for index in 0..self.rows.len() {
            let row = self.rows[index].0.clone();
            if !row.is_held() {
                continue;
            }
            if row.status() == SalaryLaunchStatus::Withdrawing {
                let reason = self.withdrawal_reason(&row);
                self.withdrawal_event(&row, reason);
            } else if let (Some(amount), Some(change_id)) =
                (row.pending_amount(), row.amount_change_id())
            {
                self.publish_amount(index, change_id, amount);
            }
            self.effects.retried += 1;
        }
    }

    /// On the locked rows (CR D1-L1): no month the ledger holds, from the salary's start,
    /// may fall before the first due month of the admission.
    fn check_admission(&self, terms: &SalaryTerms) -> Result<(), DomainError> {
        let first = first_due_month(terms.starts_month(), self.employee.admitted_on());
        let outside = self
            .rows
            .iter()
            .map(|(row, _)| row)
            .filter(|row| row.holds_the_month())
            .map(SalaryLaunch::due_month)
            .filter(|month| *month >= terms.starts_month() && *month < first)
            .min();
        match outside {
            Some(month) => Err(DomainError::Invalid {
                field: "admitted_on",
                message: admission_past_launch_message(month),
            }),
            None => Ok(()),
        }
    }

    /// Why the person's other record holds the month. The clerk may cancel a launched salary in
    /// finance without staff hearing of it: once the month is out of `paid`, nothing holds it.
    fn held_by_other(
        &self,
        reference_month: Month,
        paid: Option<&BTreeSet<Month>>,
    ) -> Option<&'static str> {
        self.held_elsewhere
            .get(&reference_month)
            .copied()
            .filter(|code| {
                *code != OTHER_RECORD_SALARY
                    || paid.is_none_or(|paid| paid.contains(&reference_month))
            })
    }

    /// Asks again the rows `due` picks; `paid` is `None` when finance wasn't read. A `Rejected` row whose reference month is in `paid`
    /// is left as it is, with no write and no event: finance would now accept it and a
    /// second `Salário` would be registered next to the one paid by hand (AC-33). It is
    /// re-checked on every decision, so a manual payment canceled later frees it (AC-34),
    /// and it counts in `skipped_paid`.
    fn ask_again(
        &mut self,
        terms: &SalaryTerms,
        paid: Option<&BTreeSet<Month>>,
        due: impl Fn(&SalaryLaunch, DateTime<Utc>) -> bool,
    ) -> Result<(), DomainError> {
        let now = self.now;
        let first = first_due_month(terms.starts_month(), self.employee.admitted_on());
        for index in 0..self.rows.len() {
            let month = self.rows[index].0.due_month();
            if month < first
                || !self.within(month)
                || self.stops.covers(self.rows[index].0.reference_month())
                || !due(&self.rows[index].0, now)
            {
                continue;
            }
            let reference = self.rows[index].0.reference_month();
            if let Some(code) = self.held_by_other(reference, paid) {
                if self.rows[index].0.hold(code) {
                    self.rows[index].1 = true;
                }
                continue;
            }
            if self.rows[index].0.status() == SalaryLaunchStatus::Rejected
                && paid.is_some_and(|paid| paid.contains(&reference))
            {
                self.effects.skipped_paid += 1;
                continue;
            }
            let due_on = terms.due_rule().due_on(month)?;
            let row_terms = self.terms_for(
                terms,
                self.rows[index].0.reference_month(),
                self.rows[index].0.days_to_pay(),
            );
            if self.rows[index].0.request_again(&row_terms, due_on, now) {
                self.rows[index].1 = true;
                let row = self.rows[index].0.clone();
                self.request(&row);
                self.effects.retried += 1;
            }
        }
        Ok(())
    }

    /// Launches the missing months of the window. A month the ledger already holds is never
    /// touched, so an automatic launch (also a registered `Salário` in `paid`) is neither
    /// skipped nor withdrawn by the guard; only a month with no ledger row whose reference
    /// month is in `paid` is left out (AC-33), and the window moves on by the calendar.
    fn schedule(
        &mut self,
        terms: &SalaryTerms,
        today: NaiveDate,
        paid: &BTreeSet<Month>,
    ) -> Result<(), DomainError> {
        let window = salary_window(
            terms.starts_month(),
            self.employee.admitted_on(),
            self.employee.terminated_on(),
            today,
        );
        let held: BTreeSet<Month> = self
            .rows
            .iter()
            .filter(|(row, _)| row.holds_the_month())
            .map(|(row, _)| row.due_month())
            .collect();
        for planned in planned_months(terms.due_rule(), window)? {
            if held.contains(&planned.due_month) || self.stops.covers(planned.reference_month) {
                continue;
            }
            let held_by_other = self.held_by_other(planned.reference_month, Some(paid));
            if held_by_other.is_none() && paid.contains(&planned.reference_month) {
                self.effects.skipped_paid += 1;
                continue;
            }
            self.insert(terms, planned, held_by_other);
        }
        Ok(())
    }

    /// `false` when the month is written without asking finance: another record holds it.
    fn insert(
        &mut self,
        terms: &SalaryTerms,
        planned: PlannedMonth,
        held_by_other: Option<&'static str>,
    ) -> bool {
        let days = worked_days(
            planned.reference_month,
            self.employee.admitted_on(),
            self.employee.terminated_on(),
        );
        let row_terms = self.terms_for(terms, planned.reference_month, Some(days));
        let mut launch = SalaryLaunch::new(
            self.employee.company_id(),
            self.employee.id(),
            &row_terms,
            planned,
            self.now,
        )
        .paying_days(days);
        let held = held_by_other.is_some_and(|code| launch.hold(code));
        if !held {
            self.request(&launch);
        }
        self.effects.inserted.push(launch);
        !held
    }

    /// S2: the launch of due month S is settled in full; ensure S + 1 and S + 2.
    fn settled(
        &mut self,
        launch_id: Uuid,
        today: NaiveDate,
        paid: &BTreeSet<Month>,
    ) -> Result<(), DomainError> {
        let Some(index) = self.find(launch_id) else {
            return Ok(());
        };
        let Some(terms) = self.terms() else {
            return Ok(());
        };
        let settled = self.rows[index].0.due_month();
        self.ensure_after(&terms, settled, today, paid)
    }

    /// The ensure shared by the `Settled` event and the job (AC-42): after the settled due
    /// month S, launch S + 1 and S + 2, each only within the cap (the current month + 2),
    /// the termination bound and the first due month, when the ledger holds no live row for
    /// it and finance holds no manual `Salário` for its reference month. Repeating it
    /// inserts nothing. The month turn stays the floor.
    fn ensure_after(
        &mut self,
        terms: &SalaryTerms,
        settled: Month,
        today: NaiveDate,
        paid: &BTreeSet<Month>,
    ) -> Result<(), DomainError> {
        let cap = Month::of(today).next().next();
        let first = first_due_month(terms.starts_month(), self.employee.admitted_on());
        let mut launched = Vec::new();
        for month in [settled.next(), settled.next().next()] {
            let held = self
                .rows
                .iter()
                .any(|(row, _)| row.holds_the_month() && row.due_month() == month)
                || self
                    .effects
                    .inserted
                    .iter()
                    .any(|row| row.due_month() == month);
            if month > cap || month < first || !self.within(month) || held {
                continue;
            }
            let reference_month = reference_month_for(month);
            if self.stops.covers(reference_month) {
                continue;
            }
            let held_by_other = self.held_by_other(reference_month, Some(paid));
            if held_by_other.is_none() && paid.contains(&reference_month) {
                // `schedule` already counts the months of the window (up to C + 1); count
                // each month beyond it once, however many settled months reach it.
                if month > Month::of(today).next() && self.counted_beyond.insert(month) {
                    self.effects.skipped_paid += 1;
                }
                continue;
            }
            let planned = PlannedMonth {
                due_month: month,
                reference_month,
                due_on: terms.due_rule().due_on(month)?,
            };
            if self.insert(terms, planned, held_by_other) {
                launched.push(month);
            }
        }
        if !launched.is_empty() {
            self.effects.ensured_on_settlement += launched.len();
            let action = self.settled_action(settled, &launched);
            self.effects.actions.push(action);
        }
        Ok(())
    }

    fn settled_action(&self, settled: Month, launched: &[Month]) -> ActionPerformed {
        ActionPerformed::new(
            self.origin,
            "staff.employee.salary_launch_settled",
            "employee",
            self.employee.id(),
        )
        .after(json!({
            "settled_due_month": settled.label(),
            "launched_due_months": launched.iter().map(|month| month.label()).collect::<Vec<_>>(),
        }))
        .read_permission(PAYMENT_READ)
        .subject_ids(self.employee.subject_ids())
    }

    /// The terms at the amount in force for `reference` (AC-46): the history for the months
    /// before a raise, the latest amount from it on, for the days the month pays (FOL F2).
    fn terms_for(&self, terms: &SalaryTerms, reference: Month, worked: Option<i16>) -> SalaryTerms {
        let amount = self.history.amount_for(reference, terms.amount());
        terms.with_amount(worked.map_or(amount, |days| proportional(amount, reference, days)))
    }

    /// A corrected admission, or a termination in the admission month, changes the days the
    /// launched months pay. Answers the rows to ask finance about; a month still `requested`
    /// refuses, as in a raise. An edited month with a payment keeps its days.
    fn recount_days(&mut self, with_payment: &BTreeSet<Month>) -> Result<Vec<usize>, DomainError> {
        let Some(terms) = self.terms() else {
            return Ok(Vec::new());
        };
        let admitted_on = self.employee.admitted_on();
        let first = first_due_month(terms.starts_month(), admitted_on);
        let mut recounted = Vec::new();
        for (index, (row, dirty)) in self.rows.iter_mut().enumerate() {
            if !row.holds_the_month() || row.due_month() < first {
                continue;
            }
            if row.scheduled_amount().is_some() && with_payment.contains(&row.reference_month()) {
                continue;
            }
            if !row.recount_days(worked_days(
                row.reference_month(),
                admitted_on,
                self.employee.terminated_on(),
            )) {
                continue;
            }
            if row.status() == SalaryLaunchStatus::Requested {
                return Err(launch_pending());
            }
            *dirty = true;
            recounted.push(index);
        }
        Ok(recounted)
    }

    /// Asks finance for the new amount of the recounted months, but the ones a raise in the
    /// same change already asked.
    fn ask_recounted(&mut self, recounted: &[usize]) {
        let Some(terms) = self.terms() else {
            return;
        };
        for &index in recounted {
            let row = &self.rows[index].0;
            let amount = self
                .terms_for(&terms, row.reference_month(), row.days_to_pay())
                .amount();
            if row.pending_amount() != Some(amount) {
                self.ask_amount(index, amount);
            }
        }
    }

    /// `false` when the row isn't `launched`, already has the amount, or was edited by hand:
    /// an edited month only takes note of what the salary gives.
    fn ask_amount(&mut self, index: usize, amount: i64) -> bool {
        if self.rows[index].0.reschedule(amount) {
            self.rows[index].1 = true;
            return false;
        }
        let change_id = Uuid::now_v7();
        if !self.rows[index].0.request_amount_change(amount, change_id) {
            return false;
        }
        self.publish_amount(index, change_id, amount);
        true
    }

    fn publish_amount(&mut self, index: usize, change_id: Uuid, amount: i64) {
        self.rows[index].1 = true;
        let row = &self.rows[index].0;
        self.effects.events.push(EventEnvelope::new(
            self.origin,
            &EmployeeSalaryLaunchAmountChanged {
                company_id: row.company_id(),
                launch_id: row.id(),
                change_id,
                amount,
            },
        ));
    }

    fn edit_amount(
        &mut self,
        launch_id: Uuid,
        amount: i64,
        reason: &str,
    ) -> Result<(), DomainError> {
        let (Some(index), Some(terms)) = (self.find(launch_id), self.terms()) else {
            return Err(launch_not_editable());
        };
        let row = &self.rows[index].0;
        let before = row.amount();
        let scheduled = self
            .terms_for(&terms, row.reference_month(), row.days_to_pay())
            .amount();
        let change_id = Uuid::now_v7();
        self.rows[index]
            .0
            .edit_amount(amount, scheduled, change_id)?;
        self.publish_amount(index, change_id, amount);
        let row = &self.rows[index].0;
        let action = ActionPerformed::new(
            self.origin,
            "staff.employee.salary_launch_edit",
            "employee",
            self.employee.id(),
        )
        .before(json!({ "amount": before }))
        .after(json!({
            "launch_id": row.id(),
            "due_month": row.due_month().label(),
            "reference_month": row.reference_month().label(),
            "amount": amount,
            "scheduled_amount": scheduled,
            "reason": reason,
        }))
        .personal_fields(["/amount", "/scheduled_amount", "/reason"])
        .read_permission(PAYMENT_READ)
        .subject_ids(self.employee.subject_ids());
        self.effects.actions.push(action);
        Ok(())
    }

    /// FOL F7: nothing launches a stopped month, and the ones already launched are withdrawn,
    /// but the ones with a payment.
    fn stop(
        &mut self,
        stop: &SalaryStop,
        with_payment: &BTreeSet<Month>,
    ) -> Result<(), DomainError> {
        let Some(stops) = self.stops.with(stop.clone()) else {
            return Err(DomainError::Rule {
                code: "salary_already_stopped",
                message: "O salário deste mês já está parado.".to_string(),
            });
        };
        let now = self.now;
        let mut canceled = Vec::new();
        for index in 0..self.rows.len() {
            let row = &mut self.rows[index].0;
            let reference = row.reference_month();
            if !stop.covers(reference) || with_payment.contains(&reference) {
                continue;
            }
            let outcome = row.stop(now);
            if outcome == Withdrawal::None {
                continue;
            }
            let row = row.clone();
            self.rows[index].1 = true;
            self.effects.withdrawn_months.push(row.due_month());
            canceled.push(reference.label());
            if outcome == Withdrawal::Started {
                self.withdrawal_event(&row, WithdrawalReason::Stopped);
            }
        }
        self.effects.stops = Some(stops.clone());
        self.stops = stops;
        let action = self
            .stop_action("staff.employee.salary_stop")
            .after(json!({
                "first_month": stop.first.label(),
                "last_month": stop.last.map(Month::label),
                "reason": stop.reason,
                "canceled_months": canceled,
            }))
            .personal_fields(["/reason"]);
        self.effects.actions.push(action);
        Ok(())
    }

    /// FOL F7: the months from `first` on are launched again; the stopped ones before it
    /// stay out. A month finance is still canceling is launched again by the next job.
    fn resume(
        &mut self,
        first: Month,
        today: NaiveDate,
        paid: &BTreeSet<Month>,
    ) -> Result<(), DomainError> {
        let Some(stops) = self.stops.resumed(first) else {
            return Err(DomainError::Rule {
                code: "salary_not_stopped",
                message: "O salário não está parado a partir deste mês.".to_string(),
            });
        };
        self.effects.stops = Some(stops.clone());
        self.stops = stops;
        self.keep_requested();
        if let Some(terms) = self.terms() {
            self.schedule(&terms, today, paid)?;
        }
        let launched: Vec<String> = self
            .effects
            .launched()
            .iter()
            .map(|row| row.reference_month().label())
            .collect();
        let action = self
            .stop_action("staff.employee.salary_resume")
            .after(json!({ "first_month": first.label(), "launched_months": launched }));
        self.effects.actions.push(action);
        Ok(())
    }

    fn stop_action(&self, action: &'static str) -> ActionPerformed {
        ActionPerformed::new(self.origin, action, "employee", self.employee.id())
            .read_permission(PAYMENT_READ)
            .subject_ids(self.employee.subject_ids())
    }

    /// S3: the amount changed from `raise.start`. The history keeps the old amount for the
    /// months before it, and each launched month from it on is asked to change (a month
    /// still `requested` in range refuses: it would be created with the old amount).
    fn raise(&mut self, raise: &SalaryRaise) -> Result<(), DomainError> {
        let Some(terms) = self.terms() else {
            return Ok(());
        };
        if self.rows.iter().any(|(row, _)| {
            row.status() == SalaryLaunchStatus::Requested && row.reference_month() >= raise.start
        }) {
            return Err(launch_pending());
        }
        self.history = self
            .history
            .raised(raise.previous_amount, raise.start, terms.amount());
        self.effects.history = Some(self.history.clone());
        for index in 0..self.rows.len() {
            let reference = self.rows[index].0.reference_month();
            if reference < raise.start {
                continue;
            }
            let amount = self
                .terms_for(&terms, reference, self.rows[index].0.days_to_pay())
                .amount();
            if self.ask_amount(index, amount) {
                self.effects.amount_changed_months.push(reference);
            }
        }
        let months: Vec<String> = self
            .effects
            .amount_changed_months
            .iter()
            .map(|month| month.label())
            .collect();
        let history: Vec<serde_json::Value> = self
            .history
            .rows()
            .iter()
            .map(|(until, amount)| json!({ "until": until.label(), "amount": amount }))
            .collect();
        let action = ActionPerformed::new(
            self.origin,
            "staff.employee.salary_raise",
            "employee",
            self.employee.id(),
        )
        .after(json!({
            "starts_reference_month": raise.start.label(),
            "previous_amount": raise.previous_amount,
            "amount": terms.amount(),
            "amount_changed_months": months,
            "history": history,
        }))
        .personal_fields(["/previous_amount", "/amount", "/history"])
        .read_permission(PAYMENT_READ)
        .subject_ids(self.employee.subject_ids());
        self.effects.actions.push(action);
        Ok(())
    }

    fn amount_changed(&mut self, launch_id: Uuid, change_id: Uuid, finance_amount: i64) {
        let Some(index) = self.find(launch_id) else {
            return;
        };
        let before = self.rows[index].0.amount();
        if !self.rows[index].0.amount_changed(change_id) {
            self.resend_amount(index, change_id, finance_amount);
            return;
        }
        self.rows[index].1 = true;
        let row = self.rows[index].0.clone();
        let action = ActionPerformed::new(
            self.origin,
            "staff.employee.salary_launch_amount",
            "employee",
            self.employee.id(),
        )
        .before(json!({ "amount": before }))
        .after(json!({
            "launch_id": row.id(),
            "due_month": row.due_month().label(),
            "reference_month": row.reference_month().label(),
            "amount": row.amount(),
            "outcome": "changed",
        }))
        .personal_fields(["/amount"])
        .read_permission(PAYMENT_READ)
        .subject_ids(self.employee.subject_ids());
        self.effects.actions.push(action);
    }

    /// A stale answer that left finance on a superseded amount: ask for the target again
    /// (ADR 0015 Delta A.10), one event, audited.
    fn resend_amount(&mut self, index: usize, stale_change_id: Uuid, finance_amount: i64) {
        let new_change_id = Uuid::now_v7();
        let Some(target) = self.rows[index]
            .0
            .resend_amount_change(finance_amount, new_change_id)
        else {
            return;
        };
        self.rows[index].1 = true;
        let row = self.rows[index].0.clone();
        self.effects.events.push(EventEnvelope::new(
            self.origin,
            &EmployeeSalaryLaunchAmountChanged {
                company_id: row.company_id(),
                launch_id: row.id(),
                change_id: new_change_id,
                amount: target,
            },
        ));
        let action = ActionPerformed::new(
            self.origin,
            "staff.employee.salary_launch_amount_resent",
            "employee",
            self.employee.id(),
        )
        .before(json!({ "finance_amount": finance_amount }))
        .after(json!({
            "launch_id": row.id(),
            "due_month": row.due_month().label(),
            "reference_month": row.reference_month().label(),
            "amount": target,
            "stale_change_id": stale_change_id,
            "change_id": new_change_id,
        }))
        .personal_fields(["/finance_amount", "/amount"])
        .read_permission(PAYMENT_READ)
        .subject_ids(self.employee.subject_ids());
        self.effects.actions.push(action);
    }

    fn amount_change_refused(&mut self, launch_id: Uuid, change_id: Uuid, code: &str) {
        let Some(index) = self.find(launch_id) else {
            return;
        };
        let row = &mut self.rows[index].0;
        let changed = if code == PERIOD_CLOSED {
            row.amount_change_id() == Some(change_id) && row.hold_for_reopen()
        } else {
            row.amount_change_refused(change_id)
        };
        if !changed {
            return;
        }
        self.rows[index].1 = true;
        let row = self.rows[index].0.clone();
        let action = ActionPerformed::new(
            self.origin,
            "staff.employee.salary_launch_amount",
            "employee",
            self.employee.id(),
        )
        .after(json!({
            "launch_id": row.id(),
            "due_month": row.due_month().label(),
            "reference_month": row.reference_month().label(),
            "outcome": "refused",
            "code": code,
        }))
        .read_permission(PAYMENT_READ)
        .subject_ids(self.employee.subject_ids());
        self.effects.actions.push(action);
    }

    fn find(&self, launch_id: Uuid) -> Option<usize> {
        self.rows.iter().position(|(row, _)| row.id() == launch_id)
    }

    fn registered(&mut self, launch_id: Uuid, employee_payment_id: Uuid, title_id: Uuid) {
        let Some(index) = self.find(launch_id) else {
            return;
        };
        let outcome = self.rows[index].0.registered(employee_payment_id, title_id);
        if outcome == Registration::Ignored {
            return;
        }
        self.rows[index].1 = true;
        let row = self.rows[index].0.clone();
        self.effects.actions.push(self.launch_action(&row));
        if outcome == Registration::Withdrawing {
            let reason = self.withdrawal_reason(&row);
            self.withdrawal_event(&row, reason);
        }
    }

    fn replaced_by_manual(&mut self, launch_id: Uuid) {
        let Some(index) = self.find(launch_id) else {
            return;
        };
        if !self.rows[index].0.replaced_by_manual() {
            return;
        }
        self.rows[index].1 = true;
        let row = self.rows[index].0.clone();
        let action = self.cancel_record(&row, "reason", json!("replaced_by_manual"));
        self.effects.actions.push(action);
    }

    /// `audit`: `None` records nothing; `Some(code)` records the withdrawal's outcome.
    fn answer(
        &mut self,
        launch_id: Uuid,
        apply: impl FnOnce(&mut SalaryLaunch) -> bool,
        audit: Option<Option<&str>>,
    ) {
        let Some(index) = self.find(launch_id) else {
            return;
        };
        if !apply(&mut self.rows[index].0) {
            return;
        }
        self.rows[index].1 = true;
        if let Some(code) = audit {
            let row = self.rows[index].0.clone();
            self.effects.actions.push(self.cancel_action(&row, code));
        }
    }

    fn launch_action(&self, row: &SalaryLaunch) -> ActionPerformed {
        ActionPerformed::new(
            self.origin,
            "staff.employee.salary_launch",
            "employee",
            self.employee.id(),
        )
        .after(json!({
            "launch_id": row.id(),
            "due_month": row.due_month().label(),
            "reference_month": row.reference_month().label(),
            "due_on": row.due_on(),
            "amount": row.amount(),
            "employee_payment_id": row.employee_payment_id(),
            "title_id": row.title_id(),
        }))
        .personal_fields(["/amount"])
        .read_permission(PAYMENT_READ)
        .subject_ids(self.employee.subject_ids())
    }

    fn cancel_action(&self, row: &SalaryLaunch, code: Option<&str>) -> ActionPerformed {
        self.cancel_record(row, "code", json!(code))
    }

    /// The record of a launch that stopped: the outcome plus one more field, the finance
    /// `code` of a withdrawal answer or the `reason` of a replacement by a manual payment.
    fn cancel_record(
        &self,
        row: &SalaryLaunch,
        field: &str,
        value: serde_json::Value,
    ) -> ActionPerformed {
        let mut after = json!({
            "launch_id": row.id(),
            "due_month": row.due_month().label(),
            "employee_payment_id": row.employee_payment_id(),
            "title_id": row.title_id(),
            "outcome": row.status().as_str(),
        });
        after[field] = value;
        ActionPerformed::new(
            self.origin,
            "staff.employee.salary_launch_cancel",
            "employee",
            self.employee.id(),
        )
        .after(after)
        .read_permission(PAYMENT_READ)
        .subject_ids(self.employee.subject_ids())
    }
}
