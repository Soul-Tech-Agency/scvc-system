use std::collections::BTreeSet;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::period_lock::{hold_periods, period_key};
use shared_kernel::{RepositoryError, contention, outbox};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::unit_of_work::company_key;
use super::{conflict, corrupt};
use crate::application::repositories::traits::month_close_repository::{
    AccountCloseEntry, MonthAccount, MonthCloseEntry, MonthCloseRepository, MonthCloseWrite,
    MonthMarkEntry, MonthReopen, MonthReopenWrite, MonthsRecord, NewMonthClose, ReopenEntry,
};
use crate::enterprise::statement::month_close::{
    AccountTimeline, MonthCloseCause, STOCK_LOCK_ACTIVE, open_required,
};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::statement_mode::StatementMode;

pub struct PgMonthCloseRepository {
    pool: PgPool,
}

impl PgMonthCloseRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// The closed months the stock is locked in; none while `STOCK_LOCK_ACTIVE` is off.
pub async fn find_closed_months(
    pool: &PgPool,
    company_id: Uuid,
    months: &[NaiveDate],
) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
    closed_months_under(STOCK_LOCK_ACTIVE, pool, company_id, months).await
}

/// The closed months the payroll and the received notes are locked in; the stock's switch does not
/// reach them.
pub async fn find_live_month_closes(
    pool: &PgPool,
    company_id: Uuid,
    months: &[NaiveDate],
) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
    closed_months_under(true, pool, company_id, months).await
}

async fn closed_months_under(
    lock_active: bool,
    pool: &PgPool,
    company_id: Uuid,
    months: &[NaiveDate],
) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
    if !lock_active || months.is_empty() {
        return Ok(BTreeSet::new());
    }
    let closed: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT month FROM finance.month_closes
         WHERE company_id = $1 AND month = ANY($2) AND reopened_at IS NULL",
    )
    .bind(company_id)
    .bind(months)
    .fetch_all(pool)
    .await?;
    Ok(closed.into_iter().collect())
}

type AccountRow = (
    Uuid,
    String,
    String,
    NaiveDate,
    Option<NaiveDate>,
    Option<String>,
    Option<NaiveDate>,
    Option<i64>,
    Option<NaiveDate>,
);

type ReopenColumns = (Option<Uuid>, Option<DateTime<Utc>>, Option<String>);

fn reopen((by, at, reason): ReopenColumns) -> Option<ReopenEntry> {
    match (by, at, reason) {
        (Some(by), Some(at), Some(reason)) => Some(ReopenEntry { by, at, reason }),
        _ => None,
    }
}

macro_rules! accounts_sql {
    () => {
        "SELECT a.id, a.name, a.kind, a.opening_on,
                (a.deleted_at AT TIME ZONE 'America/Sao_Paulo')::date,
                s.statement_mode, s.first_close_month, s.version,
                (SELECT max(c.month) FROM finance.account_period_closes c
                 WHERE c.company_id = a.company_id AND c.account_id = a.id
                   AND c.reopened_at IS NULL)
         FROM finance.accounts a
         LEFT JOIN finance.account_close_settings s
           ON s.account_id = a.id AND s.company_id = a.company_id
         WHERE a.company_id = $1 AND a.deleted_at IS NULL
         ORDER BY a.id"
    };
}

pub(crate) async fn month_accounts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<MonthAccount>, RepositoryError> {
    accounts_in(conn, company_id, false).await
}

async fn accounts_in(
    conn: &mut PgConnection,
    company_id: Uuid,
    lock: bool,
) -> Result<Vec<MonthAccount>, RepositoryError> {
    let rows: Vec<AccountRow> = sqlx::query_as(if lock {
        concat!(accounts_sql!(), " FOR SHARE OF a")
    } else {
        accounts_sql!()
    })
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|error| contention(error.into()))?;
    rows.into_iter()
        .map(
            |(id, name, kind, opening_on, removed_on, setting, first, version, last)| {
                let kind = kind.parse::<AccountKind>().map_err(corrupt)?;
                let setting = setting
                    .as_deref()
                    .map(str::parse::<StatementMode>)
                    .transpose()
                    .map_err(corrupt)?;
                Ok(MonthAccount {
                    id,
                    name,
                    kind,
                    mode: StatementMode::of(kind, setting),
                    removed: removed_on.is_some(),
                    timeline: AccountTimeline {
                        opening_on,
                        removed_on,
                        first_close_month: first,
                        moved_months: BTreeSet::new(),
                    },
                    settings_version: version.unwrap_or_default(),
                    last_closed_month: last,
                })
            },
        )
        .collect()
}

type CloseRow = (
    Uuid,
    Uuid,
    NaiveDate,
    Uuid,
    DateTime<Utc>,
    Option<Uuid>,
    Option<DateTime<Utc>>,
    Option<String>,
);

type MonthRow = (
    Uuid,
    NaiveDate,
    Uuid,
    DateTime<Utc>,
    String,
    Option<Uuid>,
    Option<DateTime<Utc>>,
    Option<String>,
);

pub(crate) async fn account_closes(
    conn: &mut PgConnection,
    company_id: Uuid,
    from: NaiveDate,
) -> Result<Vec<AccountCloseEntry>, RepositoryError> {
    let rows: Vec<CloseRow> = sqlx::query_as(
        "SELECT id, account_id, month, closed_by, closed_at, reopened_by, reopened_at,
                reopen_reason
         FROM finance.account_period_closes
         WHERE company_id = $1 AND month >= $2
         ORDER BY month, closed_at, id",
    )
    .bind(company_id)
    .bind(from)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, account_id, month, closed_by, closed_at, by, at, reason)| AccountCloseEntry {
                id,
                account_id,
                month,
                closed_by,
                closed_at,
                reopen: reopen((by, at, reason)),
            },
        )
        .collect())
}

pub(crate) async fn month_closes(
    conn: &mut PgConnection,
    company_id: Uuid,
    from: NaiveDate,
) -> Result<Vec<MonthCloseEntry>, RepositoryError> {
    let rows: Vec<MonthRow> = sqlx::query_as(
        "SELECT id, month, closed_by, closed_at, close_cause, reopened_by, reopened_at,
                reopen_reason
         FROM finance.month_closes
         WHERE company_id = $1 AND month >= $2
         ORDER BY month, closed_at, id",
    )
    .bind(company_id)
    .bind(from)
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|(id, month, closed_by, closed_at, cause, by, at, reason)| {
            Ok(MonthCloseEntry {
                id,
                month,
                closed_by,
                closed_at,
                cause: MonthCloseCause::parse(&cause).ok_or_else(|| {
                    RepositoryError::Unexpected("an unknown month close cause".into())
                })?,
                reopen: reopen((by, at, reason)),
            })
        })
        .collect()
}

type MonthMarkRow = (Uuid, NaiveDate, Uuid, Option<i64>, DateTime<Utc>);

async fn month_marks(
    conn: &mut PgConnection,
    company_id: Uuid,
    from: NaiveDate,
) -> Result<Vec<MonthMarkEntry>, RepositoryError> {
    let rows: Vec<MonthMarkRow> = sqlx::query_as(
        "SELECT month_close_id, month, invoice_id, invoice_number, occurred_at
         FROM finance.month_close_marks
         WHERE company_id = $1 AND month >= $2
         ORDER BY occurred_at, id",
    )
    .bind(company_id)
    .bind(from)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(month_close_id, month, invoice_id, invoice_number, occurred_at)| MonthMarkEntry {
                month_close_id,
                month,
                invoice_id,
                invoice_number,
                occurred_at,
            },
        )
        .collect())
}

async fn take_keys(
    conn: &mut PgConnection,
    keys: &[String],
    lock: &'static str,
) -> Result<(), RepositoryError> {
    let previous: String = sqlx::query_scalar("SELECT current_setting('lock_timeout')")
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query("SELECT set_config('lock_timeout', '5s', true)")
        .execute(&mut *conn)
        .await?;
    for key in keys {
        sqlx::query(lock)
            .bind(key)
            .execute(&mut *conn)
            .await
            .map_err(|error| contention(error.into()))?;
    }
    sqlx::query("SELECT set_config('lock_timeout', $1, true)")
        .bind(previous)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub(crate) async fn hold_month_close_keys(
    conn: &mut PgConnection,
    company_id: Uuid,
    month: NaiveDate,
) -> Result<(), RepositoryError> {
    let mut keys = [period_key(company_id, month), company_key(company_id)];
    keys.sort();
    take_keys(
        conn,
        &keys,
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
    )
    .await
}

pub(crate) async fn share_company_key(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<(), RepositoryError> {
    take_keys(
        conn,
        &[company_key(company_id)],
        "SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))",
    )
    .await
}

pub(crate) async fn live_month_close(
    conn: &mut PgConnection,
    company_id: Uuid,
    month: NaiveDate,
) -> Result<Option<Uuid>, RepositoryError> {
    sqlx::query_scalar(
        "SELECT id FROM finance.month_closes
         WHERE company_id = $1 AND month = $2 AND reopened_at IS NULL
         FOR UPDATE",
    )
    .bind(company_id)
    .bind(month)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| contention(error.into()))
}

pub(crate) async fn open_required_accounts(
    conn: &mut PgConnection,
    company_id: Uuid,
    month: NaiveDate,
) -> Result<Vec<(Uuid, String)>, RepositoryError> {
    let accounts = accounts_in(conn, company_id, true).await?;
    let closed: BTreeSet<Uuid> = sqlx::query_scalar::<_, Uuid>(
        "SELECT account_id FROM finance.account_period_closes
         WHERE company_id = $1 AND month = $2 AND reopened_at IS NULL",
    )
    .bind(company_id)
    .bind(month)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    let open: BTreeSet<Uuid> = open_required(
        accounts
            .iter()
            .map(|account| (account.id, &account.timeline)),
        month,
        &closed,
    )
    .into_iter()
    .collect();
    let mut named: Vec<(Uuid, String)> = accounts
        .into_iter()
        .filter(|account| open.contains(&account.id))
        .map(|account| (account.id, account.name))
        .collect();
    named.sort_by_key(|(id, name)| (name.to_lowercase(), *id));
    Ok(named)
}

pub(crate) async fn insert_month_close(
    conn: &mut PgConnection,
    close: &NewMonthClose,
    cause: MonthCloseCause,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(close.id)
    .bind(close.company_id)
    .bind(close.month)
    .bind(close.closed_by)
    .bind(close.closed_at)
    .bind(cause.as_str())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn begin(pool: &PgPool) -> Result<Transaction<'static, Postgres>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL lock_timeout = '10s'")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

#[async_trait]
impl MonthCloseRepository for PgMonthCloseRepository {
    async fn record(
        &self,
        company_id: Uuid,
        from: NaiveDate,
    ) -> Result<MonthsRecord, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let record = MonthsRecord {
            accounts: month_accounts(&mut tx, company_id).await?,
            account_closes: account_closes(&mut tx, company_id, from).await?,
            month_closes: month_closes(&mut tx, company_id, from).await?,
            marks: month_marks(&mut tx, company_id, from).await?,
        };
        tx.commit().await?;
        Ok(record)
    }

    async fn close_month(
        &self,
        close: &NewMonthClose,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<MonthCloseWrite, RepositoryError> {
        let mut tx = begin(&self.pool).await?;
        hold_month_close_keys(&mut tx, close.company_id, close.month).await?;
        if live_month_close(&mut tx, close.company_id, close.month)
            .await?
            .is_some()
        {
            tx.rollback().await?;
            return Ok(MonthCloseWrite::AlreadyClosed);
        }
        let open = open_required_accounts(&mut tx, close.company_id, close.month).await?;
        if !open.is_empty() {
            tx.rollback().await?;
            return Ok(MonthCloseWrite::OpenAccounts(open));
        }
        insert_month_close(&mut tx, close, MonthCloseCause::Manual).await?;
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(MonthCloseWrite::Closed)
    }

    async fn reopen_month(
        &self,
        reopen: &MonthReopen,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<MonthReopenWrite, RepositoryError> {
        let mut tx = begin(&self.pool).await?;
        hold_periods(&mut tx, &[(reopen.company_id, reopen.month)]).await?;
        let Some(live) = live_month_close(&mut tx, reopen.company_id, reopen.month).await? else {
            tx.rollback().await?;
            return Ok(MonthReopenWrite::NotClosed);
        };
        if live != reopen.id {
            return Err(conflict("month_closes"));
        }
        let updated = sqlx::query(
            "UPDATE finance.month_closes
             SET reopened_by = $3, reopened_at = $4, reopen_reason = $5,
                 reopen_cause = 'month_reopen'
             WHERE company_id = $1 AND id = $2 AND reopened_at IS NULL",
        )
        .bind(reopen.company_id)
        .bind(reopen.id)
        .bind(reopen.reopened_by)
        .bind(reopen.reopened_at)
        .bind(reopen.reason.as_str())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict("month_closes"));
        }
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(MonthReopenWrite::Reopened)
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod write_tests;
