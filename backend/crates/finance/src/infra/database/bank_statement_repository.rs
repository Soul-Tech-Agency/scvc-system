use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::period_lock::share_periods;
use shared_kernel::{RepositoryError, contention, outbox};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::application::repositories::traits::bank_statement_repository::{
    BankStatementRepository, CloseRecord, DroppedMatch, LiveMonthClose, MatchWrite, NewExclusion,
    NewMatch, PeriodRecord, Pick, StatementAccount, StatementWrite, SystemEntry, SystemOrigin,
};
use crate::application::repositories::traits::unit_of_work::{
    STATEMENT_LINE_GONE, STATEMENT_LINE_MATCHED,
};
use crate::enterprise::entities::account::{Account, AccountRecord, BankDetails};
use crate::enterprise::entities::bank_statement::{
    BankStatement, BankStatementRecord, StatementLine, TypedBalance, last_day,
};
use crate::enterprise::statement::month_close::MonthCloseCause;
use crate::enterprise::statement::ofx::LedgerBalance;
use crate::enterprise::statement::pairing::paired_lines;
use crate::enterprise::statement::reconcile::{Exclusion, ManualMatch};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::statement_mode::StatementMode;

pub struct PgBankStatementRepository {
    pool: PgPool,
}

impl PgBankStatementRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct AccountRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: String,
    opening_balance: i64,
    opening_on: NaiveDate,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    restored_at: Option<DateTime<Utc>>,
    bank_code: Option<String>,
    branch: Option<String>,
    number: Option<String>,
    statement_mode: Option<String>,
}

#[derive(sqlx::FromRow)]
struct StatementRow {
    id: Uuid,
    company_id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
    file_id: Uuid,
    sha256: Vec<u8>,
    size_bytes: i32,
    period_start: NaiveDate,
    period_end: NaiveDate,
    ledger_balance: Option<i64>,
    ledger_balance_on: Option<NaiveDate>,
    typed_balance: Option<i64>,
    typed_by: Option<Uuid>,
    typed_at: Option<DateTime<Utc>>,
    line_count_file: i32,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    retain_until: NaiveDate,
    version: i64,
}

#[derive(sqlx::FromRow)]
struct LineRow {
    id: Uuid,
    position: i32,
    posted_on: NaiveDate,
    amount: i64,
    fitid: String,
    memo: String,
}

impl From<LineRow> for StatementLine {
    fn from(row: LineRow) -> Self {
        StatementLine {
            id: row.id,
            position: row.position,
            posted_on: row.posted_on,
            amount: row.amount,
            fitid: row.fitid,
            memo: row.memo,
        }
    }
}

fn unexpected(message: &'static str) -> RepositoryError {
    RepositoryError::Unexpected(message.into())
}

fn count(value: usize) -> Result<i32, RepositoryError> {
    i32::try_from(value).map_err(|_| unexpected("a statement count does not fit an integer"))
}

impl AccountRow {
    fn into_statement_account(self) -> Result<StatementAccount, RepositoryError> {
        let bank = match (&self.bank_code, &self.branch, &self.number) {
            (Some(code), Some(branch), Some(number)) => {
                Some(BankDetails::new(code, branch, number).map_err(corrupt)?)
            }
            _ => None,
        };
        let kind = self.kind.parse::<AccountKind>().map_err(corrupt)?;
        let setting = self
            .statement_mode
            .as_deref()
            .map(str::parse::<StatementMode>)
            .transpose()
            .map_err(corrupt)?;
        let account = Account::restore(AccountRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            kind,
            bank,
            opening_balance: self.opening_balance,
            opening_on: self.opening_on,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
            restored_at: self.restored_at,
        })
        .map_err(corrupt)?;
        Ok(StatementAccount {
            account,
            mode: StatementMode::of(kind, setting),
        })
    }
}

impl StatementRow {
    fn into_statement(self, lines: Vec<StatementLine>) -> Result<BankStatement, RepositoryError> {
        let sha256: [u8; 32] = self
            .sha256
            .try_into()
            .map_err(|_| unexpected("a statement file's sha256 is not 32 bytes"))?;
        let ledger = match (self.ledger_balance, self.ledger_balance_on) {
            (Some(amount), Some(as_of)) => Some(LedgerBalance { amount, as_of }),
            _ => None,
        };
        let typed = match (self.typed_balance, self.typed_by, self.typed_at) {
            (Some(amount), Some(by), Some(at)) => Some(TypedBalance { amount, by, at }),
            _ => None,
        };
        BankStatement::restore(BankStatementRecord {
            id: self.id,
            company_id: self.company_id,
            account_id: self.account_id,
            month: self.month,
            file_id: self.file_id,
            sha256,
            size_bytes: usize::try_from(self.size_bytes).unwrap_or_default(),
            period_start: self.period_start,
            period_end: self.period_end,
            ledger,
            typed,
            line_count_file: usize::try_from(self.line_count_file).unwrap_or_default(),
            uploaded_by: self.uploaded_by,
            uploaded_at: self.uploaded_at,
            retain_until: self.retain_until,
            version: self.version,
            lines,
        })
        .map_err(corrupt)
    }
}

async fn lines_of(
    conn: &mut PgConnection,
    company_id: Uuid,
    statement_id: Uuid,
) -> Result<Vec<StatementLine>, RepositoryError> {
    let rows: Vec<LineRow> = sqlx::query_as(
        "SELECT id, position, posted_on, amount, fitid, memo
         FROM finance.bank_statement_lines
         WHERE company_id = $1 AND statement_id = $2
         ORDER BY position, id",
    )
    .bind(company_id)
    .bind(statement_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(StatementLine::from).collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PeriodState {
    Open,
    Closed,
    WithoutStatement,
}

async fn open_period(
    conn: &mut PgConnection,
    statement: &BankStatement,
) -> Result<bool, RepositoryError> {
    Ok(period_state(conn, statement).await? != PeriodState::Closed)
}

async fn period_state(
    conn: &mut PgConnection,
    statement: &BankStatement,
) -> Result<PeriodState, RepositoryError> {
    share_periods(conn, &[(statement.company_id(), statement.month())]).await?;
    let kind: Option<String> = sqlx::query_scalar(
        "SELECT kind FROM finance.accounts
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
         FOR SHARE",
    )
    .bind(statement.account_id())
    .bind(statement.company_id())
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| contention(error.into()))?;
    let Some(kind) = kind else {
        return Err(conflict("accounts"));
    };
    let setting: Option<String> = sqlx::query_scalar(
        "SELECT statement_mode FROM finance.account_close_settings
         WHERE company_id = $1 AND account_id = $2",
    )
    .bind(statement.company_id())
    .bind(statement.account_id())
    .fetch_optional(&mut *conn)
    .await?;
    let kind = kind.parse::<AccountKind>().map_err(corrupt)?;
    let setting = setting
        .as_deref()
        .map(str::parse::<StatementMode>)
        .transpose()
        .map_err(corrupt)?;
    let closed: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM finance.account_period_closes
           WHERE account_id = $1 AND month >= $2 AND reopened_at IS NULL
         )",
    )
    .bind(statement.account_id())
    .bind(statement.month())
    .fetch_one(&mut *conn)
    .await?;
    Ok(if closed {
        PeriodState::Closed
    } else if StatementMode::of(kind, setting) != StatementMode::WithStatement {
        PeriodState::WithoutStatement
    } else {
        PeriodState::Open
    })
}

async fn upload_refusal<T>(
    conn: &mut PgConnection,
    statement: &BankStatement,
) -> Result<Option<StatementWrite<T>>, RepositoryError> {
    Ok(match period_state(conn, statement).await? {
        PeriodState::Open => None,
        PeriodState::Closed => Some(StatementWrite::PeriodClosed),
        PeriodState::WithoutStatement => Some(StatementWrite::NotExpected),
    })
}

async fn insert_file(
    conn: &mut PgConnection,
    statement: &BankStatement,
    content: &[u8],
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.bank_statement_files (id, company_id, content, sha256, size_bytes)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(statement.file_id())
    .bind(statement.company_id())
    .bind(content)
    .bind(statement.sha256().as_slice())
    .bind(count(statement.size_bytes())?)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_lines(
    conn: &mut PgConnection,
    statement: &BankStatement,
) -> Result<(), RepositoryError> {
    let lines = statement.lines();
    sqlx::query(
        "INSERT INTO finance.bank_statement_lines
           (id, company_id, statement_id, position, posted_on, amount, fitid, memo)
         SELECT line.id, $1, $2, line.position, line.posted_on, line.amount, line.fitid, line.memo
         FROM UNNEST($3::uuid[], $4::int4[], $5::date[], $6::int8[], $7::text[], $8::text[])
           AS line (id, position, posted_on, amount, fitid, memo)",
    )
    .bind(statement.company_id())
    .bind(statement.id())
    .bind(lines.iter().map(|line| line.id).collect::<Vec<_>>())
    .bind(lines.iter().map(|line| line.position).collect::<Vec<_>>())
    .bind(lines.iter().map(|line| line.posted_on).collect::<Vec<_>>())
    .bind(lines.iter().map(|line| line.amount).collect::<Vec<_>>())
    .bind(
        lines
            .iter()
            .map(|line| line.fitid.clone())
            .collect::<Vec<_>>(),
    )
    .bind(
        lines
            .iter()
            .map(|line| line.memo.clone())
            .collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn match_lines(
    conn: &mut PgConnection,
    statement: &BankStatement,
) -> Result<Vec<(Uuid, Uuid)>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT ml.match_id, ml.line_id
         FROM finance.statement_match_lines ml
         JOIN finance.statement_matches m ON m.id = ml.match_id
         WHERE m.company_id = $1 AND m.statement_id = $2
         ORDER BY ml.match_id, ml.line_id",
    )
    .bind(statement.company_id())
    .bind(statement.id())
    .fetch_all(&mut *conn)
    .await?)
}

fn dropped_matches(
    matches: &[(Uuid, Uuid)],
    paired: &HashMap<Uuid, Uuid>,
    old: &[StatementLine],
) -> Vec<DroppedMatch> {
    let mut grouped: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (match_id, line_id) in matches {
        grouped.entry(*match_id).or_default().push(*line_id);
    }
    let mut dropped: Vec<DroppedMatch> = grouped
        .into_iter()
        .filter(|(_, line_ids)| !line_ids.iter().all(|id| paired.contains_key(id)))
        .map(|(match_id, line_ids)| {
            let lines: Vec<&StatementLine> = old
                .iter()
                .filter(|line| line_ids.contains(&line.id))
                .collect();
            DroppedMatch {
                match_id,
                posted_on: lines
                    .iter()
                    .map(|line| line.posted_on)
                    .min()
                    .unwrap_or_default(),
                total: lines.iter().map(|line| line.amount).sum(),
                line_count: lines.len(),
            }
        })
        .collect();
    dropped.sort_by_key(|found| (found.posted_on, found.match_id));
    dropped
}

async fn repoint(
    conn: &mut PgConnection,
    company_id: Uuid,
    statement_id: Uuid,
    paired: &HashMap<Uuid, Uuid>,
    dropped: &[DroppedMatch],
) -> Result<(), RepositoryError> {
    let (old, new): (Vec<Uuid>, Vec<Uuid>) = paired.iter().map(|(old, new)| (*old, *new)).unzip();
    let dropped_ids: Vec<Uuid> = dropped.iter().map(|found| found.match_id).collect();
    sqlx::query(
        "UPDATE finance.statement_match_lines ml SET line_id = pair.new
         FROM UNNEST($2::uuid[], $3::uuid[]) AS pair (old, new)
         WHERE ml.company_id = $1 AND ml.line_id = pair.old AND NOT (ml.match_id = ANY($4))",
    )
    .bind(company_id)
    .bind(&old)
    .bind(&new)
    .bind(&dropped_ids)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE finance.statement_auto_exclusions e SET line_id = pair.new
         FROM UNNEST($3::uuid[], $4::uuid[]) AS pair (old, new)
         WHERE e.company_id = $1 AND e.statement_id = $2 AND e.line_id = pair.old",
    )
    .bind(company_id)
    .bind(statement_id)
    .bind(&old)
    .bind(&new)
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM finance.statement_matches WHERE company_id = $1 AND id = ANY($2)")
        .bind(company_id)
        .bind(&dropped_ids)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn update_header(
    conn: &mut PgConnection,
    statement: &BankStatement,
) -> Result<(), RepositoryError> {
    let ledger = statement.ledger();
    let typed = statement.typed();
    let updated = sqlx::query(
        "UPDATE finance.bank_statements
         SET file_id = $3, period_start = $4, period_end = $5,
             ledger_balance = $6, ledger_balance_on = $7,
             typed_balance = $8, typed_by = $9, typed_at = $10,
             line_count_file = $11, uploaded_by = $12, uploaded_at = $13, retain_until = $14,
             version = version + 1
         WHERE id = $1 AND company_id = $2 AND version = $15",
    )
    .bind(statement.id())
    .bind(statement.company_id())
    .bind(statement.file_id())
    .bind(statement.period_start())
    .bind(statement.period_end())
    .bind(ledger.map(|ledger| ledger.amount))
    .bind(ledger.map(|ledger| ledger.as_of))
    .bind(typed.map(|typed| typed.amount))
    .bind(typed.map(|typed| typed.by))
    .bind(typed.map(|typed| typed.at))
    .bind(count(statement.line_count_file())?)
    .bind(statement.uploaded_by())
    .bind(statement.uploaded_at())
    .bind(statement.retain_until())
    .bind(statement.version())
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 1 {
        Ok(())
    } else {
        Err(conflict("bank_statements"))
    }
}

#[derive(sqlx::FromRow)]
struct EntryRow {
    id: Uuid,
    occurred_on: NaiveDate,
    amount: i64,
    origin: String,
    description: String,
    category_name: Option<String>,
    counterpart_account_id: Option<Uuid>,
    counterpart_account_name: Option<String>,
    title_id: Option<Uuid>,
    partner_id: Option<Uuid>,
}

impl EntryRow {
    fn into_entry(self) -> Result<SystemEntry, RepositoryError> {
        let origin = match self.origin.as_str() {
            "manual" => SystemOrigin::Manual,
            "settlement" => SystemOrigin::Settlement,
            "transfer" => SystemOrigin::Transfer,
            "intercompany" => SystemOrigin::Intercompany,
            "card_bill" => SystemOrigin::CardBill,
            "card_refund" => SystemOrigin::CardRefund,
            "credit_return" => SystemOrigin::CreditReturn,
            _ => return Err(unexpected("a transaction has an unknown origin")),
        };
        Ok(SystemEntry {
            id: self.id,
            occurred_on: self.occurred_on,
            amount: self.amount,
            origin,
            description: self.description,
            category_name: self.category_name,
            counterpart_account_id: self.counterpart_account_id,
            counterpart_account_name: self.counterpart_account_name,
            title_id: self.title_id,
            partner_id: self.partner_id,
        })
    }
}

#[derive(sqlx::FromRow)]
struct MatchRow {
    id: Uuid,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    line_ids: Vec<Uuid>,
    transaction_ids: Vec<Uuid>,
}

#[derive(sqlx::FromRow)]
struct CloseRow {
    id: Uuid,
    month: NaiveDate,
    closed_by: Uuid,
    closed_at: DateTime<Utc>,
    system_balance: i64,
    compared_balance: i64,
    compared_source: String,
    reopened: bool,
}

fn sorted_picks(picks: &[Pick]) -> Vec<Pick> {
    let mut picks = picks.to_vec();
    picks.sort_by_key(|pick| pick.id);
    picks.dedup_by_key(|pick| pick.id);
    picks
}

async fn lines_unchanged(
    conn: &mut PgConnection,
    statement: &BankStatement,
    lines: &[Pick],
) -> Result<bool, RepositoryError> {
    let lines = sorted_picks(lines);
    let found: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT l.id, l.amount
         FROM finance.bank_statement_lines l
         JOIN finance.bank_statements s ON s.id = l.statement_id AND s.company_id = l.company_id
         WHERE l.company_id = $1 AND l.statement_id = $2 AND s.account_id = $3 AND s.month = $4
           AND l.id = ANY($5)
         ORDER BY l.id",
    )
    .bind(statement.company_id())
    .bind(statement.id())
    .bind(statement.account_id())
    .bind(statement.month())
    .bind(lines.iter().map(|pick| pick.id).collect::<Vec<_>>())
    .fetch_all(&mut *conn)
    .await?;
    Ok(found
        .iter()
        .map(|(id, amount)| Pick {
            id: *id,
            amount: *amount,
        })
        .eq(lines.iter().copied()))
}

async fn transactions_unchanged(
    conn: &mut PgConnection,
    statement: &BankStatement,
    transactions: &[Pick],
) -> Result<bool, RepositoryError> {
    let transactions = sorted_picks(transactions);
    let found: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, CASE WHEN direction = 'in' THEN amount ELSE -amount END
         FROM finance.transactions
         WHERE company_id = $1 AND account_id = $2 AND deleted_at IS NULL
           AND occurred_on BETWEEN $3 AND $4 AND id = ANY($5)
         ORDER BY id
         FOR SHARE",
    )
    .bind(statement.company_id())
    .bind(statement.account_id())
    .bind(statement.month())
    .bind(last_day(statement.month()))
    .bind(transactions.iter().map(|pick| pick.id).collect::<Vec<_>>())
    .fetch_all(&mut *conn)
    .await
    .map_err(|error| contention(error.into()))?;
    Ok(found
        .iter()
        .map(|(id, amount)| Pick {
            id: *id,
            amount: *amount,
        })
        .eq(transactions.iter().copied()))
}

async fn share_statement(
    conn: &mut PgConnection,
    statement: &BankStatement,
) -> Result<bool, RepositoryError> {
    let found: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.bank_statements
         WHERE id = $1 AND company_id = $2 AND account_id = $3 AND month = $4
         FOR SHARE",
    )
    .bind(statement.id())
    .bind(statement.company_id())
    .bind(statement.account_id())
    .bind(statement.month())
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| contention(error.into()))?;
    Ok(found.is_some())
}

fn already_matched(error: &RepositoryError) -> bool {
    matches!(
        error,
        RepositoryError::Conflict(constraint)
            if constraint == "statement_match_lines_line_key"
                || constraint == "statement_match_transactions_transaction_key"
    )
}

async fn insert_match(
    conn: &mut PgConnection,
    statement: &BankStatement,
    new: &NewMatch,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.statement_matches
           (id, company_id, statement_id, account_id, month, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(new.id)
    .bind(statement.company_id())
    .bind(statement.id())
    .bind(statement.account_id())
    .bind(statement.month())
    .bind(new.created_by)
    .bind(new.created_at)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO finance.statement_match_lines (match_id, line_id, company_id)
         SELECT $1, line_id, $2 FROM UNNEST($3::uuid[]) AS line_id ORDER BY line_id",
    )
    .bind(new.id)
    .bind(statement.company_id())
    .bind(
        sorted_picks(&new.lines)
            .iter()
            .map(|pick| pick.id)
            .collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO finance.statement_match_transactions
           (match_id, transaction_id, company_id)
         SELECT $1, transaction_id, $2
         FROM UNNEST($3::uuid[]) AS transaction_id ORDER BY transaction_id",
    )
    .bind(new.id)
    .bind(statement.company_id())
    .bind(
        sorted_picks(&new.transactions)
            .iter()
            .map(|pick| pick.id)
            .collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The match of a line with the lançamento the same commit has just inserted. The commit already
/// holds the month's key and the account.
pub(super) async fn write_posted_match(
    conn: &mut PgConnection,
    statement: &BankStatement,
    new: &NewMatch,
) -> Result<(), RepositoryError> {
    if !share_statement(conn, statement).await?
        || !lines_unchanged(conn, statement, &new.lines).await?
    {
        return Err(RepositoryError::Conflict(STATEMENT_LINE_GONE.to_string()));
    }
    match insert_match(conn, statement, new).await {
        Err(error) if already_matched(&error) => Err(RepositoryError::Conflict(
            STATEMENT_LINE_MATCHED.to_string(),
        )),
        other => other,
    }
}

async fn closed(tx: Transaction<'_, Postgres>) -> Result<(), RepositoryError> {
    tx.rollback().await?;
    Ok(())
}

#[async_trait]
impl BankStatementRepository for PgBankStatementRepository {
    async fn account(
        &self,
        company_id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<StatementAccount>, RepositoryError> {
        let row: Option<AccountRow> = sqlx::query_as(
            "SELECT a.id, a.company_id, a.name, a.kind, a.opening_balance, a.opening_on,
                    a.version, a.created_at, a.deleted_at, a.restored_at, b.bank_code, b.branch, b.number,
                    s.statement_mode
             FROM finance.accounts a
             LEFT JOIN finance.bank_accounts b ON b.account_id = a.id
             LEFT JOIN finance.account_close_settings s
               ON s.account_id = a.id AND s.company_id = a.company_id
             WHERE a.company_id = $1 AND a.id = $2 AND a.deleted_at IS NULL",
        )
        .bind(company_id)
        .bind(account_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(AccountRow::into_statement_account).transpose()
    }

    async fn bank_accounts(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<(Uuid, BankDetails)>, RepositoryError> {
        let rows: Vec<(Uuid, String, String, String)> = sqlx::query_as(
            "SELECT a.id, b.bank_code, b.branch, b.number
             FROM finance.accounts a
             JOIN finance.bank_accounts b ON b.account_id = a.id
             WHERE a.company_id = $1 AND a.deleted_at IS NULL
             ORDER BY a.id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(id, code, branch, number)| {
                BankDetails::new(&code, &branch, &number)
                    .map(|details| (id, details))
                    .map_err(corrupt)
            })
            .collect()
    }

    async fn find(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<BankStatement>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let row: Option<StatementRow> = sqlx::query_as(
            "SELECT s.id, s.company_id, s.account_id, s.month, s.file_id, f.sha256, f.size_bytes,
                    s.period_start, s.period_end, s.ledger_balance, s.ledger_balance_on,
                    s.typed_balance, s.typed_by, s.typed_at, s.line_count_file, s.uploaded_by,
                    s.uploaded_at, s.retain_until, s.version
             FROM finance.bank_statements s
             JOIN finance.bank_statement_files f
               ON f.id = s.file_id AND f.company_id = s.company_id
             WHERE s.company_id = $1 AND s.account_id = $2 AND s.month = $3",
        )
        .bind(company_id)
        .bind(account_id)
        .bind(month)
        .fetch_optional(&mut *conn)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let lines = lines_of(&mut conn, company_id, row.id).await?;
        row.into_statement(lines).map(Some)
    }

    async fn find_header(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<BankStatement>, RepositoryError> {
        let row: Option<StatementRow> = sqlx::query_as(
            "SELECT s.id, s.company_id, s.account_id, s.month, s.file_id, f.sha256, f.size_bytes,
                    s.period_start, s.period_end, s.ledger_balance, s.ledger_balance_on,
                    s.typed_balance, s.typed_by, s.typed_at, s.line_count_file, s.uploaded_by,
                    s.uploaded_at, s.retain_until, s.version
             FROM finance.bank_statements s
             JOIN finance.bank_statement_files f
               ON f.id = s.file_id AND f.company_id = s.company_id
             WHERE s.company_id = $1 AND s.account_id = $2 AND s.month = $3",
        )
        .bind(company_id)
        .bind(account_id)
        .bind(month)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| row.into_statement(Vec::new())).transpose()
    }

    async fn create(
        &self,
        statement: &BankStatement,
        content: &[u8],
        action: &ActionPerformed,
    ) -> Result<StatementWrite<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(refusal) = upload_refusal(&mut tx, statement).await? {
            closed(tx).await?;
            return Ok(refusal);
        }
        insert_file(&mut tx, statement, content).await?;
        let ledger = statement.ledger();
        let typed = statement.typed();
        sqlx::query(
            "INSERT INTO finance.bank_statements
               (id, company_id, account_id, month, format, file_id, period_start, period_end,
                ledger_balance, ledger_balance_on, typed_balance, typed_by, typed_at,
                line_count_file, uploaded_by, uploaded_at, retain_until, version)
             VALUES ($1, $2, $3, $4, 'ofx', $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15,
                     $16, $17)",
        )
        .bind(statement.id())
        .bind(statement.company_id())
        .bind(statement.account_id())
        .bind(statement.month())
        .bind(statement.file_id())
        .bind(statement.period_start())
        .bind(statement.period_end())
        .bind(ledger.map(|ledger| ledger.amount))
        .bind(ledger.map(|ledger| ledger.as_of))
        .bind(typed.map(|typed| typed.amount))
        .bind(typed.map(|typed| typed.by))
        .bind(typed.map(|typed| typed.at))
        .bind(count(statement.line_count_file())?)
        .bind(statement.uploaded_by())
        .bind(statement.uploaded_at())
        .bind(statement.retain_until())
        .bind(statement.version())
        .execute(&mut *tx)
        .await?;
        insert_lines(&mut tx, statement).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(StatementWrite::Done(()))
    }

    async fn replace(
        &self,
        statement: &BankStatement,
        content: &[u8],
        action: &ActionPerformed,
    ) -> Result<StatementWrite<Vec<DroppedMatch>>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(refusal) = upload_refusal(&mut tx, statement).await? {
            closed(tx).await?;
            return Ok(refusal);
        }
        let locked: Option<(i64, Uuid)> = sqlx::query_as(
            "SELECT version, file_id FROM finance.bank_statements
             WHERE id = $1 AND company_id = $2
             FOR UPDATE",
        )
        .bind(statement.id())
        .bind(statement.company_id())
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| contention(error.into()))?;
        let Some((version, old_file_id)) = locked else {
            return Err(conflict("bank_statements"));
        };
        if version != statement.version() {
            return Err(conflict("bank_statements"));
        }
        let old = lines_of(&mut tx, statement.company_id(), statement.id()).await?;
        insert_file(&mut tx, statement, content).await?;
        insert_lines(&mut tx, statement).await?;
        let paired = paired_lines(&old, statement.lines());
        let matches = match_lines(&mut tx, statement).await?;
        let dropped = dropped_matches(&matches, &paired, &old);
        repoint(
            &mut tx,
            statement.company_id(),
            statement.id(),
            &paired,
            &dropped,
        )
        .await?;
        update_header(&mut tx, statement).await?;
        sqlx::query(
            "DELETE FROM finance.bank_statement_lines
             WHERE company_id = $1 AND statement_id = $2 AND id = ANY($3)",
        )
        .bind(statement.company_id())
        .bind(statement.id())
        .bind(old.iter().map(|line| line.id).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM finance.bank_statement_files WHERE company_id = $1 AND id = $2")
            .bind(statement.company_id())
            .bind(old_file_id)
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(StatementWrite::Done(dropped))
    }

    async fn save_balance(
        &self,
        statement: &BankStatement,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !open_period(&mut tx, statement).await? {
            closed(tx).await?;
            return Ok(StatementWrite::PeriodClosed);
        }
        let typed = statement.typed();
        let updated = sqlx::query(
            "UPDATE finance.bank_statements
             SET typed_balance = $3, typed_by = $4, typed_at = $5, version = version + 1
             WHERE id = $1 AND company_id = $2 AND version = $6",
        )
        .bind(statement.id())
        .bind(statement.company_id())
        .bind(typed.map(|typed| typed.amount))
        .bind(typed.map(|typed| typed.by))
        .bind(typed.map(|typed| typed.at))
        .bind(statement.version())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict("bank_statements"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(StatementWrite::Done(()))
    }

    async fn system_side(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
        limit: usize,
    ) -> Result<Vec<SystemEntry>, RepositoryError> {
        let rows: Vec<EntryRow> = sqlx::query_as(
            "SELECT t.id, t.occurred_on,
                    CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END AS amount,
                    t.origin, t.description, c.name AS category_name,
                    other.account_id AS counterpart_account_id,
                    oa.name AS counterpart_account_name, s.title_id, ti.partner_id
             FROM finance.transactions t
             LEFT JOIN finance.settlements s
               ON t.origin = 'settlement' AND s.id = t.origin_id AND s.company_id = t.company_id
             LEFT JOIN finance.titles ti ON ti.id = s.title_id AND ti.company_id = t.company_id
             LEFT JOIN finance.partner_credits pc ON pc.settlement_id = s.id
             LEFT JOIN finance.categories c
               ON c.id = COALESCE(t.category_id, ti.category_id) AND c.company_id = t.company_id
              AND pc.id IS NULL
             LEFT JOIN finance.transactions other
               ON t.origin IN ('transfer', 'card_bill') AND other.origin = t.origin
              AND other.origin_id = t.origin_id AND other.id <> t.id
              AND other.company_id = t.company_id
             LEFT JOIN finance.accounts oa
               ON oa.id = other.account_id AND oa.company_id = t.company_id
             WHERE t.company_id = $1 AND t.account_id = $2 AND t.deleted_at IS NULL
               AND t.occurred_on BETWEEN $3 AND $4
             ORDER BY t.occurred_on, t.id
             LIMIT $5",
        )
        .bind(company_id)
        .bind(account_id)
        .bind(month)
        .bind(last_day(month))
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(EntryRow::into_entry).collect()
    }

    async fn system_balance(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        as_of: NaiveDate,
    ) -> Result<i64, RepositoryError> {
        let balance: Option<i64> = sqlx::query_scalar(
            "SELECT (a.opening_balance + COALESCE((
                       SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
                       FROM finance.transactions t
                       WHERE t.company_id = a.company_id AND t.account_id = a.id
                         AND t.deleted_at IS NULL AND t.occurred_on <= $3
                     ), 0))::bigint
             FROM finance.accounts a
             WHERE a.company_id = $1 AND a.id = $2",
        )
        .bind(company_id)
        .bind(account_id)
        .bind(as_of)
        .fetch_optional(&self.pool)
        .await?;
        Ok(balance.unwrap_or_default())
    }

    async fn manual_matches(
        &self,
        company_id: Uuid,
        statement_id: Uuid,
    ) -> Result<Vec<ManualMatch>, RepositoryError> {
        let rows: Vec<MatchRow> = sqlx::query_as(
            "SELECT m.id, m.created_by, m.created_at,
                    ARRAY(SELECT ml.line_id FROM finance.statement_match_lines ml
                          WHERE ml.match_id = m.id AND ml.company_id = m.company_id
                          ORDER BY ml.line_id) AS line_ids,
                    ARRAY(SELECT mt.transaction_id FROM finance.statement_match_transactions mt
                          WHERE mt.match_id = m.id AND mt.company_id = m.company_id
                          ORDER BY mt.transaction_id) AS transaction_ids
             FROM finance.statement_matches m
             WHERE m.company_id = $1 AND m.statement_id = $2
             ORDER BY m.id",
        )
        .bind(company_id)
        .bind(statement_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| ManualMatch {
                id: row.id,
                line_ids: row.line_ids,
                transaction_ids: row.transaction_ids,
                created_by: row.created_by,
                created_at: row.created_at,
            })
            .collect())
    }

    async fn exclusions(
        &self,
        company_id: Uuid,
        statement_id: Uuid,
    ) -> Result<Vec<Exclusion>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT line_id, transaction_id FROM finance.statement_auto_exclusions
             WHERE company_id = $1 AND statement_id = $2
             ORDER BY line_id, transaction_id",
        )
        .bind(company_id)
        .bind(statement_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(line_id, transaction_id)| Exclusion {
                line_id,
                transaction_id,
            })
            .collect())
    }

    async fn period_record(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<PeriodRecord, RepositoryError> {
        let first_close_month: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT first_close_month FROM finance.account_close_settings
             WHERE company_id = $1 AND account_id = $2",
        )
        .bind(company_id)
        .bind(account_id)
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        let last_live_close: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT max(month) FROM finance.account_period_closes
             WHERE company_id = $1 AND account_id = $2 AND reopened_at IS NULL",
        )
        .bind(company_id)
        .bind(account_id)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<CloseRow> = sqlx::query_as(
            "SELECT id, month, closed_by, closed_at, system_balance, compared_balance,
                    compared_source, reopened_at IS NOT NULL AS reopened
             FROM finance.account_period_closes
             WHERE company_id = $1 AND account_id = $2
               AND month >= ($3::date - INTERVAL '1 month')::date
             ORDER BY month, closed_at, id",
        )
        .bind(company_id)
        .bind(account_id)
        .bind(month)
        .fetch_all(&self.pool)
        .await?;
        let month_closes: Vec<(NaiveDate, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT month, close_cause, closed_at FROM finance.month_closes
             WHERE company_id = $1 AND month >= $2 AND reopened_at IS NULL
             ORDER BY month",
        )
        .bind(company_id)
        .bind(month)
        .fetch_all(&self.pool)
        .await?;
        let month_closes = month_closes
            .into_iter()
            .map(|(month, cause, closed_at)| {
                MonthCloseCause::parse(&cause)
                    .map(|cause| LiveMonthClose {
                        month,
                        cause,
                        closed_at,
                    })
                    .ok_or_else(|| {
                        RepositoryError::Unexpected("an unknown month close cause".into())
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(PeriodRecord {
            first_close_month,
            last_live_close,
            month_closes,
            closes: rows
                .into_iter()
                .map(|row| CloseRecord {
                    id: row.id,
                    month: row.month,
                    closed_by: row.closed_by,
                    closed_at: row.closed_at,
                    system_balance: row.system_balance,
                    compared_balance: row.compared_balance,
                    compared_source: row.compared_source,
                    reopened: row.reopened,
                })
                .collect(),
        })
    }

    async fn create_match(
        &self,
        statement: &BankStatement,
        new: &NewMatch,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<MatchWrite>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !open_period(&mut tx, statement).await? {
            closed(tx).await?;
            return Ok(StatementWrite::PeriodClosed);
        }
        if !share_statement(&mut tx, statement).await?
            || !lines_unchanged(&mut tx, statement, &new.lines).await?
            || !transactions_unchanged(&mut tx, statement, &new.transactions).await?
        {
            return Err(conflict("statement_matches"));
        }
        match insert_match(&mut tx, statement, new).await {
            Err(error) if already_matched(&error) => {
                tx.rollback().await?;
                return Ok(StatementWrite::Done(MatchWrite::AlreadyMatched));
            }
            other => other?,
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(StatementWrite::Done(MatchWrite::Written))
    }

    async fn remove_match(
        &self,
        statement: &BankStatement,
        match_id: Uuid,
        by: Uuid,
        at: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<bool>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !open_period(&mut tx, statement).await? {
            closed(tx).await?;
            return Ok(StatementWrite::PeriodClosed);
        }
        if !share_statement(&mut tx, statement).await? {
            tx.rollback().await?;
            return Ok(StatementWrite::Done(false));
        }
        sqlx::query(
            "INSERT INTO finance.statement_auto_exclusions
               (statement_id, line_id, transaction_id, company_id, created_by, created_at)
             SELECT m.statement_id, l.line_id, t.transaction_id, m.company_id, $5, $6
             FROM finance.statement_matches m
             JOIN finance.statement_match_lines l
               ON l.match_id = m.id AND l.company_id = m.company_id
             JOIN finance.statement_match_transactions t
               ON t.match_id = m.id AND t.company_id = m.company_id
             WHERE m.company_id = $1 AND m.statement_id = $2 AND m.account_id = $3 AND m.id = $4
             ORDER BY l.line_id, t.transaction_id
             ON CONFLICT (line_id, transaction_id) DO NOTHING",
        )
        .bind(statement.company_id())
        .bind(statement.id())
        .bind(statement.account_id())
        .bind(match_id)
        .bind(by)
        .bind(at)
        .execute(&mut *tx)
        .await?;
        let deleted = sqlx::query(
            "DELETE FROM finance.statement_matches
             WHERE company_id = $1 AND statement_id = $2 AND account_id = $3 AND id = $4",
        )
        .bind(statement.company_id())
        .bind(statement.id())
        .bind(statement.account_id())
        .bind(match_id)
        .execute(&mut *tx)
        .await?;
        if deleted.rows_affected() == 0 {
            tx.rollback().await?;
            return Ok(StatementWrite::Done(false));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(StatementWrite::Done(true))
    }

    async fn exclude(
        &self,
        statement: &BankStatement,
        exclusion: &NewExclusion,
        action: &ActionPerformed,
    ) -> Result<StatementWrite<MatchWrite>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !open_period(&mut tx, statement).await? {
            closed(tx).await?;
            return Ok(StatementWrite::PeriodClosed);
        }
        if !share_statement(&mut tx, statement).await?
            || !lines_unchanged(&mut tx, statement, &[exclusion.line]).await?
            || !transactions_unchanged(&mut tx, statement, &[exclusion.transaction]).await?
        {
            return Err(conflict("statement_auto_exclusions"));
        }
        let inserted = sqlx::query(
            "INSERT INTO finance.statement_auto_exclusions
               (statement_id, line_id, transaction_id, company_id, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (line_id, transaction_id) DO NOTHING",
        )
        .bind(statement.id())
        .bind(exclusion.line.id)
        .bind(exclusion.transaction.id)
        .bind(statement.company_id())
        .bind(exclusion.created_by)
        .bind(exclusion.created_at)
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() == 0 {
            tx.rollback().await?;
            return Ok(StatementWrite::Done(MatchWrite::AlreadyMatched));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(StatementWrite::Done(MatchWrite::Written))
    }
}

#[cfg(test)]
mod tests;
