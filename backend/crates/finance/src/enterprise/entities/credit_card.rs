use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::capped_money;
use uuid::Uuid;

use crate::enterprise::value_objects::bill_state::BillState;
use crate::enterprise::value_objects::calendar::{add_months, first_of_month};
use crate::enterprise::value_objects::card_entry_kind::CardEntryKind;

/// ADR 0053: the most installments one entry has.
pub const MAX_INSTALLMENTS: i16 = 99;

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn day_in(month: NaiveDate, day: u32) -> NaiveDate {
    (28..=day)
        .rev()
        .chain([day])
        .find_map(|day| month.with_day(day))
        .unwrap_or(month)
}

/// The days a bill closes and is due. A due day up to the closing day is one of the next month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BillDays {
    closing: i16,
    due: i16,
}

impl BillDays {
    pub fn new(closing: i16, due: i16) -> Result<Self, DomainError> {
        for (field, day) in [("closing_day", closing), ("due_day", due)] {
            if !(1..=31).contains(&day) {
                return Err(invalid(field, "Informe um dia de 1 a 31."));
            }
        }
        Ok(Self { closing, due })
    }

    pub fn closing(&self) -> i16 {
        self.closing
    }

    pub fn due(&self) -> i16 {
        self.due
    }

    fn closes_on(&self, month: NaiveDate) -> NaiveDate {
        day_in(month, u32::from(self.closing.unsigned_abs()))
    }

    fn due_on(&self, month: NaiveDate) -> NaiveDate {
        let month = if self.due > self.closing {
            month
        } else {
            add_months(month, 1)
        };
        day_in(month, u32::from(self.due.unsigned_abs()))
    }
}

/// The days of the bills from a month on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardTerm {
    pub from_month: NaiveDate,
    pub days: BillDays,
}

/// One bill: a card and the calendar month it closes in (ADR 0053 D4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardBill {
    pub id: Uuid,
    pub company_id: Uuid,
    pub card_id: Uuid,
    pub month: NaiveDate,
    pub closes_on: NaiveDate,
    pub due_on: NaiveDate,
}

/// A bill with the figures of `finance.card_bill_figures`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillFigures {
    pub bill: CardBill,
    pub total: i64,
    pub paid: i64,
    pub taken: i64,
    pub credit_in: i64,
    pub credit_out: i64,
    pub open_amount: i64,
}

impl BillFigures {
    pub fn state(&self, today: NaiveDate) -> BillState {
        if today < self.bill.closes_on {
            BillState::Open
        } else if self.open_amount == 0 && self.taken == 0 {
            BillState::Paid
        } else if self.open_amount > 0 && self.bill.due_on < today {
            BillState::Overdue
        } else if self.paid > 0 {
            BillState::PartiallyPaid
        } else {
            BillState::Closed
        }
    }
}

/// What each month's bill has open once `entry` enters, by the rule of
/// `finance.card_bill_figures`: a credit left in a bill reduces the next ones, in order.
pub fn open_after(bills: &[BillFigures], entry: &CardEntry) -> BTreeMap<NaiveDate, i64> {
    let mut owed: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    for figures in bills {
        *owed.entry(figures.bill.month).or_default() +=
            figures.total - figures.paid - figures.taken;
    }
    for part in &entry.installments {
        *owed.entry(part.month).or_default() += part.amount;
    }
    let mut credit = 0;
    for amount in owed.values_mut() {
        let left = *amount - credit;
        credit = (-left).max(0);
        *amount = left.max(0);
    }
    owed
}

/// A credit card's bills: its account, the day they start, the optional limit and the days, from
/// each month on, in ascending order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditCard {
    card_id: Uuid,
    company_id: Uuid,
    account_id: Uuid,
    controlled_from: NaiveDate,
    limit: Option<i64>,
    terms: Vec<CardTerm>,
}

pub struct CreditCardRecord {
    pub card_id: Uuid,
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub controlled_from: NaiveDate,
    pub limit: Option<i64>,
    pub terms: Vec<CardTerm>,
}

fn checked_limit(limit: Option<i64>) -> Result<Option<i64>, DomainError> {
    if let Some(limit) = limit {
        capped_money("limit", limit)?;
        if limit <= 0 {
            return Err(invalid("limit", "O limite deve ser maior que zero."));
        }
    }
    Ok(limit)
}

impl CreditCard {
    /// The first term starts one bill before the first purchase's, or at the earliest bill with a
    /// starting debt.
    pub fn new(
        card_id: Uuid,
        company_id: Uuid,
        account_id: Uuid,
        controlled_from: NaiveDate,
        limit: Option<i64>,
        days: BillDays,
        opening_months: impl Iterator<Item = NaiveDate>,
    ) -> Result<Self, DomainError> {
        let mut card = Self {
            card_id,
            company_id,
            account_id,
            controlled_from,
            limit: checked_limit(limit)?,
            terms: vec![CardTerm {
                from_month: first_of_month(controlled_from),
                days,
            }],
        };
        let first_bill = card.month_of(controlled_from);
        let before = first_bill
            .checked_sub_months(Months::new(1))
            .unwrap_or(first_bill);
        card.terms[0].from_month = opening_months.fold(before, NaiveDate::min);
        Ok(card)
    }

    pub fn restore(record: CreditCardRecord) -> Result<Self, DomainError> {
        if record.terms.is_empty() {
            return Err(invalid(
                "closing_day",
                "O cartão não tem dia de fechamento.",
            ));
        }
        Ok(Self {
            card_id: record.card_id,
            company_id: record.company_id,
            account_id: record.account_id,
            controlled_from: record.controlled_from,
            limit: record.limit,
            terms: record.terms,
        })
    }

    pub fn card_id(&self) -> Uuid {
        self.card_id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn account_id(&self) -> Uuid {
        self.account_id
    }

    pub fn controlled_from(&self) -> NaiveDate {
        self.controlled_from
    }

    pub fn limit(&self) -> Option<i64> {
        self.limit
    }

    pub fn terms(&self) -> &[CardTerm] {
        &self.terms
    }

    /// The days of the latest term, which may start only at the next bill.
    pub fn days(&self) -> BillDays {
        self.terms[self.terms.len() - 1].days
    }

    fn days_in(&self, month: NaiveDate) -> BillDays {
        self.terms
            .iter()
            .rev()
            .find(|term| term.from_month <= month)
            .unwrap_or(&self.terms[0])
            .days
    }

    pub fn bill(&self, month: NaiveDate) -> CardBill {
        let month = first_of_month(month);
        let days = self.days_in(month);
        CardBill {
            id: Uuid::now_v7(),
            company_id: self.company_id,
            card_id: self.card_id,
            month,
            closes_on: days.closes_on(month),
            due_on: days.due_on(month),
        }
    }

    /// The bill of a date [Q-1]: the first one that closes after it.
    pub fn month_of(&self, date: NaiveDate) -> NaiveDate {
        let month = first_of_month(date);
        if date < self.days_in(month).closes_on(month) {
            month
        } else {
            add_months(month, 1)
        }
    }

    pub fn change_limit(&mut self, limit: Option<i64>) -> Result<(), DomainError> {
        self.limit = checked_limit(limit)?;
        Ok(())
    }

    /// New days start at the bill after the one of `today`.
    pub fn change_days(&mut self, days: BillDays, today: NaiveDate) -> Option<CardTerm> {
        if days == self.days() {
            return None;
        }
        let term = CardTerm {
            from_month: add_months(self.month_of(today), 1),
            days,
        };
        self.terms.retain(|kept| kept.from_month < term.from_month);
        self.terms.push(term);
        Some(term)
    }
}

/// The part of an entry in the bill of a month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardInstallment {
    pub number: i16,
    pub month: NaiveDate,
    pub amount: i64,
}

/// One thing on a card, by bill (ADR 0053 D4). Never edited: only reversed, once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardEntry {
    pub id: Uuid,
    pub company_id: Uuid,
    pub card_id: Uuid,
    pub kind: CardEntryKind,
    pub transaction_id: Option<Uuid>,
    /// How many bills away from the ones the rule gives: -1, 0 or 1.
    pub shift: i16,
    pub created_at: DateTime<Utc>,
    pub reversed_at: Option<DateTime<Utc>>,
    pub installments: Vec<CardInstallment>,
}

/// The parts of an amount, with the leftover cents on the first.
fn split(field: &'static str, amount: i64, parts: i16) -> Result<Vec<i64>, DomainError> {
    if !(1..=MAX_INSTALLMENTS).contains(&parts) {
        return Err(invalid(
            field,
            &format!("Informe de 1 a {MAX_INSTALLMENTS} parcelas."),
        ));
    }
    let count = i64::from(parts);
    let part = amount / count;
    if part < 1 {
        return Err(invalid(field, "Cada parcela deve ter pelo menos R$ 0,01."));
    }
    let mut amounts = vec![part; usize::from(parts.unsigned_abs())];
    amounts[0] += amount % count;
    Ok(amounts)
}

/// One part in each bill, from the one of `first` on.
fn spread(first: NaiveDate, amounts: Vec<i64>) -> Vec<CardInstallment> {
    (1..)
        .zip(0..)
        .zip(amounts)
        .map(|((number, after), amount)| CardInstallment {
            number,
            month: add_months(first, after),
            amount,
        })
        .collect()
}

impl CardEntry {
    fn new(
        card: &CreditCard,
        kind: CardEntryKind,
        transaction_id: Option<Uuid>,
        installments: Vec<CardInstallment>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id: card.company_id,
            card_id: card.card_id,
            kind,
            transaction_id,
            shift: 0,
            created_at: Utc::now(),
            reversed_at: None,
            installments,
        }
    }

    /// What was already owed on one bill when the card started.
    pub fn opening(card: &CreditCard, month: NaiveDate, amount: i64) -> Result<Self, DomainError> {
        capped_money("opening", amount)?;
        if amount <= 0 {
            return Err(invalid(
                "opening",
                "O valor já devido deve ser maior que zero.",
            ));
        }
        Ok(Self::new(
            card,
            CardEntryKind::Opening,
            None,
            vec![CardInstallment {
                number: 1,
                month: first_of_month(month),
                amount,
            }],
        ))
    }

    /// A purchase of `date`: one part in each bill, from the bill of the date on.
    pub fn purchase(
        card: &CreditCard,
        transaction_id: Uuid,
        date: NaiveDate,
        amount: i64,
        installments: i16,
    ) -> Result<Self, DomainError> {
        Ok(Self::new(
            card,
            CardEntryKind::Purchase,
            Some(transaction_id),
            spread(
                card.month_of(date),
                split("installments", amount, installments)?,
            ),
        ))
    }

    /// What the bank charges (interest, annual fee, IOF), in the bill of its date.
    pub fn charge(card: &CreditCard, transaction_id: Uuid, date: NaiveDate, amount: i64) -> Self {
        Self::new(
            card,
            CardEntryKind::Charge,
            Some(transaction_id),
            spread(card.month_of(date), vec![amount]),
        )
    }

    /// Money the store gave back, in the bill of its date.
    pub fn credit(card: &CreditCard, transaction_id: Uuid, date: NaiveDate, amount: i64) -> Self {
        Self::new(
            card,
            CardEntryKind::Credit,
            Some(transaction_id),
            spread(card.month_of(date), vec![-amount]),
        )
    }

    /// The rest of the bill of `month`, in equal parts in the next ones.
    pub fn carry(
        card: &CreditCard,
        month: NaiveDate,
        amount: i64,
        parts: i16,
    ) -> Result<Self, DomainError> {
        Ok(Self::new(
            card,
            CardEntryKind::Carry,
            None,
            spread(add_months(month, 1), split("parts", amount, parts)?),
        ))
    }

    /// Moves the whole entry to `shift` bills from the ones the rule gives; `false` when it
    /// already is there.
    pub fn move_to(&mut self, shift: i16) -> Result<bool, DomainError> {
        if !(-1..=1).contains(&shift) {
            return Err(invalid(
                "shift",
                "O lançamento pode ir no máximo uma fatura para antes ou para depois.",
            ));
        }
        let by = shift - self.shift;
        let months = u32::from(by.unsigned_abs());
        for part in &mut self.installments {
            part.month = if by < 0 {
                part.month
                    .checked_sub_months(Months::new(months))
                    .unwrap_or(part.month)
            } else {
                add_months(part.month, months)
            };
        }
        self.shift = shift;
        Ok(by != 0)
    }

    pub fn reverse(&mut self) {
        self.reversed_at = Some(Utc::now());
    }
}

/// What a refund lowers (ADR 0053 D8). The category, the supplier and the planting are read from
/// there, so a later correction moves both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefundOrigin {
    Settlement(Uuid),
    /// A manual expense: a charge.
    Transaction(Uuid),
    /// A credit with no purchase in the system.
    Category(Uuid),
}

impl RefundOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            RefundOrigin::Settlement(_) => "settlement",
            RefundOrigin::Transaction(_) => "transaction",
            RefundOrigin::Category(_) => "category",
        }
    }

    pub fn id(&self) -> Uuid {
        match self {
            RefundOrigin::Settlement(id)
            | RefundOrigin::Transaction(id)
            | RefundOrigin::Category(id) => *id,
        }
    }
}

/// An expense given back, on the day of the refund. Never edited: only reversed, once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpenseRefund {
    pub id: Uuid,
    pub company_id: Uuid,
    pub origin: RefundOrigin,
    pub amount: i64,
    pub refunded_on: NaiveDate,
    pub created_at: DateTime<Utc>,
}

/// The month's (total, credit received), with or without a bill of its own (ADR 0053 D7).
pub fn compared(figures: &[BillFigures], month: NaiveDate) -> (i64, i64) {
    figures
        .iter()
        .rev()
        .find(|figures| figures.bill.month <= month)
        .map_or((0, 0), |last| {
            if last.bill.month == month {
                (last.total, last.credit_in)
            } else {
                (0, last.credit_out)
            }
        })
}

/// What the bank prints on the month's bill: its total less the credit of the bill before.
pub fn printed(figures: &[BillFigures], month: NaiveDate) -> i64 {
    let (total, credit_in) = compared(figures, month);
    total - credit_in
}

/// All or part of a bill, paid from a bank or cash account (ADR 0053 D4). It is no expense, except
/// the interest. Never edited: only reversed, once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillPayment {
    pub id: Uuid,
    pub company_id: Uuid,
    pub card_id: Uuid,
    pub bill_id: Uuid,
    pub amount: i64,
    pub paid_on: NaiveDate,
    pub bank_transaction_id: Uuid,
    pub card_transaction_id: Uuid,
    pub interest_transaction_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub reversed_at: Option<DateTime<Utc>>,
}

impl BillPayment {
    pub fn reverse(&mut self) {
        self.reversed_at = Some(Utc::now());
    }

    /// The first of these checked months whose printed total would change without this payment:
    /// the credit it passed on shrinks (ADR 0053 D7). `figures` holds every bill of the card, by
    /// month.
    pub fn credit_undone_in(
        &self,
        figures: &[BillFigures],
        checked: &[NaiveDate],
    ) -> Option<NaiveDate> {
        let (mut running, mut highest, mut credit) = (0, 0, 0);
        for bill in figures {
            if credit != bill.credit_in && checked.contains(&bill.bill.month) {
                return Some(bill.bill.month);
            }
            let undone = if bill.bill.id == self.bill_id {
                self.amount
            } else {
                0
            };
            running += bill.total - (bill.paid - undone) - bill.taken;
            highest = running.max(highest);
            credit = highest - running;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn card(controlled_from: &str, closing: i16, due: i16) -> CreditCard {
        CreditCard::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            date(controlled_from),
            None,
            BillDays::new(closing, due).unwrap(),
            std::iter::empty(),
        )
        .unwrap()
    }

    fn parts(entry: &CardEntry) -> Vec<(i16, String, i64)> {
        entry
            .installments
            .iter()
            .map(|part| (part.number, part.month.to_string(), part.amount))
            .collect()
    }

    #[test]
    fn the_bill_of_a_date_is_the_first_that_closes_after_it() {
        let card = card("2026-01-01", 25, 5);

        assert_eq!(card.month_of(date("2026-01-24")), date("2026-01-01"));
        assert_eq!(card.month_of(date("2026-01-25")), date("2026-02-01"));
        assert_eq!(card.month_of(date("2026-12-31")), date("2027-01-01"));
        let bill = card.bill(date("2026-01-01"));
        assert_eq!(
            (bill.closes_on, bill.due_on),
            (date("2026-01-25"), date("2026-02-05"))
        );
    }

    #[test]
    fn the_days_stop_at_the_end_of_a_short_month() {
        let late = card("2026-01-01", 30, 31);
        let next = card("2026-01-01", 31, 31);

        let bill = late.bill(date("2026-02-01"));
        assert_eq!(
            (bill.closes_on, bill.due_on),
            (date("2026-02-28"), date("2026-02-28"))
        );
        let bill = next.bill(date("2028-02-01"));
        assert_eq!(
            (bill.closes_on, bill.due_on),
            (date("2028-02-29"), date("2028-03-31"))
        );
        assert_eq!(late.month_of(date("2026-02-28")), date("2026-03-01"));
    }

    #[test]
    fn the_first_days_cover_the_bill_before_the_start_and_the_starting_debt() {
        let days = BillDays::new(25, 5).unwrap();
        let with = |opening: &[&str]| {
            CreditCard::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                Uuid::now_v7(),
                date("2026-01-28"),
                None,
                days,
                opening.iter().map(|month| date(month)),
            )
            .unwrap()
            .terms()[0]
                .from_month
        };

        assert_eq!(with(&[]), date("2026-01-01"));
        assert_eq!(with(&["2026-03-01", "2025-11-01"]), date("2025-11-01"));
    }

    #[test]
    fn new_days_start_after_the_current_bill_and_replace_the_planned_ones() {
        let mut card = card("2026-01-01", 25, 5);
        let today = date("2026-03-26");

        assert_eq!(card.change_days(BillDays::new(25, 5).unwrap(), today), None);
        let term = card.change_days(BillDays::new(10, 20).unwrap(), today);
        assert_eq!(term.unwrap().from_month, date("2026-05-01"));
        card.change_days(BillDays::new(12, 20).unwrap(), today);

        assert_eq!(card.terms().len(), 2);
        assert_eq!(card.bill(date("2026-04-01")).closes_on, date("2026-04-25"));
        assert_eq!(card.bill(date("2026-05-01")).closes_on, date("2026-05-12"));
        assert_eq!(card.bill(date("2026-05-01")).due_on, date("2026-05-20"));
    }

    #[test]
    fn a_purchase_splits_into_the_next_bills_with_the_leftover_on_the_first() {
        let card = card("2026-01-01", 25, 5);
        let bought = |on: &str, amount, installments| {
            CardEntry::purchase(&card, Uuid::now_v7(), date(on), amount, installments)
        };

        assert_eq!(
            parts(&bought("2026-01-20", 10_000, 3).unwrap()),
            [
                (1, "2026-01-01".to_string(), 3_334),
                (2, "2026-02-01".to_string(), 3_333),
                (3, "2026-03-01".to_string(), 3_333),
            ]
        );
        assert_eq!(
            parts(&bought("2026-01-26", 5_000, 1).unwrap()),
            [(1, "2026-02-01".to_string(), 5_000)]
        );
        for (amount, installments) in [(100, 0), (100, 100), (2, 3)] {
            assert!(matches!(
                bought("2026-01-20", amount, installments),
                Err(DomainError::Invalid {
                    field: "installments",
                    ..
                })
            ));
        }
        let all = bought("2026-01-20", 99, 99).unwrap();
        assert!(all.installments.iter().all(|part| part.amount == 1));
    }

    #[test]
    fn days_limits_and_starting_debts_out_of_range_are_refused() {
        for (closing, due, wrong) in [(0, 5, "closing_day"), (25, 32, "due_day")] {
            assert!(matches!(
                BillDays::new(closing, due),
                Err(DomainError::Invalid { field, .. }) if field == wrong
            ));
        }
        let mut card = card("2026-01-01", 25, 5);
        assert!(card.change_limit(Some(0)).is_err());
        assert!(card.change_limit(None).is_ok());
        assert!(CardEntry::opening(&card, date("2026-01-01"), 0).is_err());
    }

    #[test]
    fn the_state_follows_the_dates_and_what_is_owed() {
        let bill = card("2026-01-01", 25, 5).bill(date("2026-01-01"));
        let with = |total: i64, paid: i64, taken: i64| BillFigures {
            bill: bill.clone(),
            total,
            paid,
            taken,
            credit_in: 0,
            credit_out: 0,
            open_amount: (total - paid - taken).max(0),
        };
        for (figures, today, state) in [
            (with(400, 100, 0), "2026-01-24", BillState::Open),
            (with(400, 0, 0), "2026-01-25", BillState::Closed),
            (with(400, 100, 0), "2026-02-05", BillState::PartiallyPaid),
            (with(400, 100, 0), "2026-02-06", BillState::Overdue),
            (with(400, 400, 0), "2026-02-06", BillState::Paid),
            (with(400, 0, 400), "2026-02-06", BillState::Closed),
            (with(400, 100, 300), "2026-02-06", BillState::PartiallyPaid),
            (with(-100, 0, 0), "2026-01-25", BillState::Paid),
        ] {
            assert_eq!(figures.state(date(today)), state, "{figures:?} {today}");
        }
    }

    #[test]
    fn undoing_a_payment_changes_the_credit_a_later_bill_received() {
        let bill = |month: &str, total, paid, credit_in, credit_out| BillFigures {
            bill: card("2026-01-01", 25, 5).bill(date(month)),
            total,
            paid,
            taken: 0,
            credit_in,
            credit_out,
            open_amount: (total - paid - credit_in).max(0),
        };
        let january = bill("2026-01-01", 30_000, 40_000, 0, 10_000);
        let payment = |amount| BillPayment {
            id: Uuid::now_v7(),
            company_id: january.bill.company_id,
            card_id: january.bill.card_id,
            bill_id: january.bill.id,
            amount,
            paid_on: date("2026-02-05"),
            bank_transaction_id: Uuid::now_v7(),
            card_transaction_id: Uuid::now_v7(),
            interest_transaction_id: None,
            created_at: Utc::now(),
            reversed_at: None,
        };
        let all = [january.clone(), bill("2026-02-01", 50_000, 0, 10_000, 0)];
        let february = [date("2026-02-01")];

        assert_eq!(
            payment(5_000).credit_undone_in(&all, &february),
            Some(date("2026-02-01"))
        );
        assert_eq!(payment(5_000).credit_undone_in(&all, &[]), None);
        assert_eq!(
            payment(5_000).credit_undone_in(&all, &[date("2026-01-01")]),
            None
        );
        assert_eq!(payment(0).credit_undone_in(&all, &february), None);
    }

    #[test]
    fn a_month_without_a_bill_compares_the_credit_of_the_last_one_before() {
        let figures = |month: &str, total, credit_in, credit_out| BillFigures {
            bill: card("2026-01-01", 25, 5).bill(date(month)),
            total,
            paid: 0,
            taken: 0,
            credit_in,
            credit_out,
            open_amount: 0,
        };
        let all = [
            figures("2026-01-01", -10_000, 0, 10_000),
            figures("2026-03-01", 50_000, 10_000, 0),
        ];

        for (month, expected) in [
            ("2025-12-01", (0, 0)),
            ("2026-01-01", (-10_000, 0)),
            ("2026-02-01", (0, 10_000)),
            ("2026-03-01", (50_000, 10_000)),
            ("2026-04-01", (0, 0)),
        ] {
            assert_eq!(compared(&all, month.parse().unwrap()), expected, "{month}");
        }
    }

    #[test]
    fn a_moved_entry_takes_every_part_along_and_can_come_back() {
        let card = card("2026-01-01", 25, 5);
        let mut entry =
            CardEntry::purchase(&card, Uuid::now_v7(), date("2026-01-24"), 900, 3).unwrap();
        let before = entry.clone();

        assert!(entry.move_to(1).unwrap());
        assert_eq!(
            parts(&entry),
            [
                (1, "2026-02-01".to_string(), 300),
                (2, "2026-03-01".to_string(), 300),
                (3, "2026-04-01".to_string(), 300)
            ]
        );
        assert!(!entry.move_to(1).unwrap());
        assert!(entry.move_to(2).is_err());
        assert!(entry.move_to(0).unwrap());
        assert_eq!(entry, before);
    }

    #[test]
    fn the_rest_of_a_bill_starts_on_the_next_one_with_the_cents_first() {
        let card = card("2026-01-01", 25, 5);

        let entry = CardEntry::carry(&card, date("2026-01-01"), 40_000, 3).unwrap();

        assert_eq!(
            parts(&entry),
            [
                (1, "2026-02-01".to_string(), 13_334),
                (2, "2026-03-01".to_string(), 13_333),
                (3, "2026-04-01".to_string(), 13_333)
            ]
        );
        assert!(CardEntry::carry(&card, date("2026-01-01"), 2, 3).is_err());
        assert!(CardEntry::carry(&card, date("2026-01-01"), 40_000, 0).is_err());
    }
}
