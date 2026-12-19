use std::fmt;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::capped_money;
use uuid::Uuid;

use crate::enterprise::statement::ofx::{LedgerBalance, OfxStatement};
use crate::enterprise::value_objects::calendar::{format_date, format_month};

#[derive(Clone, PartialEq, Eq)]
pub struct StatementLine {
    pub id: Uuid,
    pub position: i32,
    pub posted_on: NaiveDate,
    pub amount: i64,
    pub fitid: String,
    pub memo: String,
}

impl fmt::Debug for StatementLine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StatementLine")
            .field("id", &self.id)
            .field("position", &self.position)
            .field("posted_on", &self.posted_on)
            .field("amount", &self.amount)
            .field("fitid", &"..")
            .field("memo", &"..")
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedBalance {
    pub amount: i64,
    pub by: Uuid,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceSource {
    File,
    Typed,
}

impl BalanceSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            BalanceSource::File => "file",
            BalanceSource::Typed => "typed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementUpload {
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub sha256: [u8; 32],
    pub size_bytes: usize,
    pub uploaded_by: Uuid,
    pub uploaded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankStatement {
    id: Uuid,
    company_id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
    file_id: Uuid,
    sha256: [u8; 32],
    size_bytes: usize,
    period_start: NaiveDate,
    period_end: NaiveDate,
    ledger: Option<LedgerBalance>,
    typed: Option<TypedBalance>,
    line_count_file: usize,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    retain_until: NaiveDate,
    version: i64,
    lines: Vec<StatementLine>,
}

pub struct BankStatementRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub month: NaiveDate,
    pub file_id: Uuid,
    pub sha256: [u8; 32],
    pub size_bytes: usize,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub ledger: Option<LedgerBalance>,
    pub typed: Option<TypedBalance>,
    pub line_count_file: usize,
    pub uploaded_by: Uuid,
    pub uploaded_at: DateTime<Utc>,
    pub retain_until: NaiveDate,
    pub version: i64,
    pub lines: Vec<StatementLine>,
}

pub fn first_day(month: NaiveDate) -> NaiveDate {
    month.with_day(1).unwrap_or(month)
}

pub fn last_day(month: NaiveDate) -> NaiveDate {
    let first = first_day(month);
    first
        .checked_add_months(chrono::Months::new(1))
        .and_then(|next| next.pred_opt())
        .unwrap_or(first)
}

fn check_month(month: NaiveDate) -> Result<(), DomainError> {
    if month.day() == 1 {
        Ok(())
    } else {
        Err(DomainError::Invalid {
            field: "month",
            message: "Informe o mês no formato aaaa-mm.".to_string(),
        })
    }
}

impl BankStatement {
    pub fn read(upload: StatementUpload, ofx: OfxStatement) -> Result<Self, DomainError> {
        check_month(upload.month)?;
        let (start, end) = (upload.month, last_day(upload.month));
        if ofx.period_start > start || ofx.period_end < end {
            return Err(DomainError::Rule {
                code: "statement_incomplete_period",
                message: format!(
                    "O extrato não cobre o mês inteiro de {}: vai de {} a {}.",
                    format_month(upload.month),
                    format_date(ofx.period_start),
                    format_date(ofx.period_end)
                ),
            });
        }
        let lines = ofx
            .lines
            .into_iter()
            .filter(|line| (start..=end).contains(&line.posted_on))
            .map(|line| StatementLine {
                id: Uuid::now_v7(),
                position: i32::try_from(line.position).unwrap_or(i32::MAX),
                posted_on: line.posted_on,
                amount: line.amount,
                fitid: line.fitid,
                memo: line.memo,
            })
            .collect();
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: upload.company_id,
            account_id: upload.account_id,
            month: upload.month,
            file_id: Uuid::now_v7(),
            sha256: upload.sha256,
            size_bytes: upload.size_bytes,
            period_start: ofx.period_start,
            period_end: ofx.period_end,
            ledger: ofx.ledger,
            typed: None,
            line_count_file: ofx.transactions_in_file,
            uploaded_by: upload.uploaded_by,
            uploaded_at: upload.uploaded_at,
            retain_until: shared_kernel::retention::retained_until(end),
            version: 0,
            lines,
        })
    }

    pub fn restore(record: BankStatementRecord) -> Result<Self, DomainError> {
        check_month(record.month)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            account_id: record.account_id,
            month: record.month,
            file_id: record.file_id,
            sha256: record.sha256,
            size_bytes: record.size_bytes,
            period_start: record.period_start,
            period_end: record.period_end,
            ledger: record.ledger,
            typed: record.typed,
            line_count_file: record.line_count_file,
            uploaded_by: record.uploaded_by,
            uploaded_at: record.uploaded_at,
            retain_until: record.retain_until,
            version: record.version,
            lines: record.lines,
        })
    }

    pub fn replacing(self, current: &BankStatement) -> Self {
        let typed = if self.has_last_day_ledger() {
            None
        } else {
            current.typed
        };
        Self {
            id: current.id,
            version: current.version,
            typed,
            ..self
        }
    }

    pub fn has_last_day_ledger(&self) -> bool {
        self.ledger
            .is_some_and(|ledger| ledger.as_of == last_day(self.month))
    }

    pub fn compared_balance(&self) -> Option<(i64, BalanceSource)> {
        match (self.ledger, self.typed) {
            (Some(ledger), _) if ledger.as_of == last_day(self.month) => {
                Some((ledger.amount, BalanceSource::File))
            }
            (_, Some(typed)) => Some((typed.amount, BalanceSource::Typed)),
            _ => None,
        }
    }

    pub fn type_balance(
        &mut self,
        amount: i64,
        by: Uuid,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let amount = capped_money("balance_cents", amount)?;
        if self.has_last_day_ledger() {
            return Err(DomainError::Invalid {
                field: "balance_cents",
                message: format!(
                    "O extrato já traz o saldo de {}.",
                    format_date(last_day(self.month))
                ),
            });
        }
        self.typed = Some(TypedBalance { amount, by, at });
        Ok(())
    }

    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn account_id(&self) -> Uuid {
        self.account_id
    }

    pub fn month(&self) -> NaiveDate {
        self.month
    }

    pub fn file_id(&self) -> Uuid {
        self.file_id
    }

    pub fn sha256(&self) -> &[u8; 32] {
        &self.sha256
    }

    pub fn size_bytes(&self) -> usize {
        self.size_bytes
    }

    pub fn period_start(&self) -> NaiveDate {
        self.period_start
    }

    pub fn period_end(&self) -> NaiveDate {
        self.period_end
    }

    pub fn ledger(&self) -> Option<LedgerBalance> {
        self.ledger
    }

    pub fn typed(&self) -> Option<TypedBalance> {
        self.typed
    }

    pub fn line_count_file(&self) -> usize {
        self.line_count_file
    }

    pub fn uploaded_by(&self) -> Uuid {
        self.uploaded_by
    }

    pub fn uploaded_at(&self) -> DateTime<Utc> {
        self.uploaded_at
    }

    pub fn retain_until(&self) -> NaiveDate {
        self.retain_until
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn lines(&self) -> &[StatementLine] {
        &self.lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::statement::ofx::{OfxAccount, OfxLine};

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn upload(month: &str) -> StatementUpload {
        StatementUpload {
            company_id: Uuid::now_v7(),
            account_id: Uuid::now_v7(),
            month: day(month),
            sha256: [7; 32],
            size_bytes: 100,
            uploaded_by: Uuid::now_v7(),
            uploaded_at: Utc::now(),
        }
    }

    fn line(position: usize, posted_on: &str, amount: i64) -> OfxLine {
        OfxLine {
            position,
            posted_on: day(posted_on),
            amount,
            fitid: format!("F{position}"),
            memo: "PIX".to_string(),
        }
    }

    fn ofx(start: &str, end: &str, ledger: Option<(i64, &str)>) -> OfxStatement {
        OfxStatement {
            account: OfxAccount {
                bank_id: "748".to_string(),
                branch_id: None,
                account_id: "1".to_string(),
            },
            period_start: day(start),
            period_end: day(end),
            ledger: ledger.map(|(amount, as_of)| LedgerBalance {
                amount,
                as_of: day(as_of),
            }),
            lines: vec![
                line(0, "2026-06-30", -100),
                line(1, "2026-07-01", 200),
                line(2, "2026-07-31", -300),
                line(3, "2026-08-01", 400),
            ],
            transactions_in_file: 5,
            zero_amounts: 1,
            duplicates: 0,
        }
    }

    #[test]
    fn keeps_only_the_lines_dated_in_the_month() {
        let statement =
            BankStatement::read(upload("2026-07-01"), ofx("2026-06-30", "2026-08-01", None))
                .unwrap();
        let amounts: Vec<i64> = statement.lines().iter().map(|line| line.amount).collect();
        assert_eq!(amounts, [200, -300]);
        assert_eq!(statement.line_count_file(), 5);
        assert_eq!(statement.lines()[0].position, 1);
    }

    #[test]
    fn refuses_a_file_that_does_not_cover_the_whole_month() {
        for (start, end) in [("2026-07-02", "2026-07-31"), ("2026-07-01", "2026-07-30")] {
            match BankStatement::read(upload("2026-07-01"), ofx(start, end, None)) {
                Err(DomainError::Rule { code, message }) => {
                    assert_eq!(code, "statement_incomplete_period");
                    assert!(
                        message
                            .starts_with("O extrato não cobre o mês inteiro de 07/2026: vai de ")
                    );
                }
                other => panic!("expected incomplete period, got {other:?}"),
            }
        }
    }

    #[test]
    fn names_both_dates_of_an_incomplete_period() {
        let refused =
            BankStatement::read(upload("2026-11-01"), ofx("2026-11-05", "2026-11-30", None))
                .unwrap_err();
        assert_eq!(
            refused.to_string(),
            "O extrato não cobre o mês inteiro de 11/2026: vai de 05/11/2026 a 30/11/2026."
        );
    }

    #[test]
    fn compares_the_ledger_balance_only_when_dated_the_last_day() {
        let on_last_day = BankStatement::read(
            upload("2026-07-01"),
            ofx("2026-07-01", "2026-07-31", Some((39_500, "2026-07-31"))),
        )
        .unwrap();
        assert_eq!(
            on_last_day.compared_balance(),
            Some((39_500, BalanceSource::File))
        );
        let earlier = BankStatement::read(
            upload("2026-07-01"),
            ofx("2026-07-01", "2026-07-31", Some((39_500, "2026-07-30"))),
        )
        .unwrap();
        assert_eq!(earlier.compared_balance(), None);
    }

    #[test]
    fn a_typed_balance_counts_when_the_file_has_none_of_the_last_day() {
        let mut statement = BankStatement::read(
            upload("2026-07-01"),
            ofx("2026-07-01", "2026-07-31", Some((1, "2026-07-30"))),
        )
        .unwrap();
        statement
            .type_balance(11_880_000, Uuid::now_v7(), Utc::now())
            .unwrap();
        assert_eq!(
            statement.compared_balance(),
            Some((11_880_000, BalanceSource::Typed))
        );
    }

    #[test]
    fn refuses_a_typed_balance_over_a_ledger_of_the_last_day() {
        let mut statement = BankStatement::read(
            upload("2026-07-01"),
            ofx("2026-07-01", "2026-07-31", Some((1, "2026-07-31"))),
        )
        .unwrap();
        match statement.type_balance(5, Uuid::now_v7(), Utc::now()) {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "balance_cents");
                assert_eq!(message, "O extrato já traz o saldo de 31/07/2026.");
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn refuses_a_typed_balance_above_the_cap() {
        let mut statement =
            BankStatement::read(upload("2026-07-01"), ofx("2026-07-01", "2026-07-31", None))
                .unwrap();
        assert!(matches!(
            statement.type_balance(10_000_000_000_001, Uuid::now_v7(), Utc::now()),
            Err(DomainError::Invalid {
                field: "balance_cents",
                ..
            })
        ));
    }

    #[test]
    fn a_replacement_keeps_the_id_and_the_typed_balance_without_a_last_day_ledger() {
        let mut current =
            BankStatement::read(upload("2026-07-01"), ofx("2026-07-01", "2026-07-31", None))
                .unwrap();
        current
            .type_balance(10, Uuid::now_v7(), Utc::now())
            .unwrap();
        let fresh =
            BankStatement::read(upload("2026-07-01"), ofx("2026-07-01", "2026-07-31", None))
                .unwrap()
                .replacing(&current);
        assert_eq!(fresh.id(), current.id());
        assert_eq!(fresh.typed(), current.typed());
        let with_ledger = BankStatement::read(
            upload("2026-07-01"),
            ofx("2026-07-01", "2026-07-31", Some((3, "2026-07-31"))),
        )
        .unwrap()
        .replacing(&current);
        assert_eq!(with_ledger.typed(), None);
        assert_eq!(
            with_ledger.compared_balance(),
            Some((3, BalanceSource::File))
        );
    }

    #[test]
    fn keeps_the_statement_five_years_from_the_next_first_of_january() {
        let statement =
            BankStatement::read(upload("2026-07-01"), ofx("2026-07-01", "2026-07-31", None))
                .unwrap();
        assert_eq!(statement.retain_until(), day("2031-12-31"));
    }

    #[test]
    fn hides_fitid_and_memo_from_debug() {
        let statement =
            BankStatement::read(upload("2026-07-01"), ofx("2026-07-01", "2026-07-31", None))
                .unwrap();
        let printed = format!("{statement:?}");
        assert!(!printed.contains("PIX") && !printed.contains("F1"));
    }
}
