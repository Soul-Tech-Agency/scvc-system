use std::collections::{BTreeSet, HashMap};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::month_close_repository::{
    AccountCloseEntry, MonthAccount, MonthCloseEntry, MonthCloseRepository, MonthsRecord,
    ReopenEntry,
};
use crate::enterprise::statement::month_close::{AccountTimeline, MonthCloseCause};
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

pub async fn find_closed_months(
    pool: &PgPool,
    company_id: Uuid,
    months: &[NaiveDate],
) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
    if months.is_empty() {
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

pub(crate) async fn month_accounts(
    conn: &mut PgConnection,
    company_id: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<MonthAccount>, RepositoryError> {
    let rows: Vec<AccountRow> = sqlx::query_as(
        "SELECT a.id, a.name, a.kind, a.opening_on,
                (a.deleted_at AT TIME ZONE 'America/Sao_Paulo')::date,
                s.statement_mode, s.first_close_month, s.version,
                (SELECT max(c.month) FROM finance.account_period_closes c
                 WHERE c.company_id = a.company_id AND c.account_id = a.id
                   AND c.reopened_at IS NULL)
         FROM finance.accounts a
         LEFT JOIN finance.account_close_settings s
           ON s.account_id = a.id AND s.company_id = a.company_id
         WHERE a.company_id = $1
         ORDER BY a.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let moved: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT DISTINCT t.account_id, date_trunc('month', t.occurred_on)::date
         FROM finance.transactions t
         JOIN finance.accounts a ON a.id = t.account_id AND a.company_id = t.company_id
         WHERE t.company_id = $1 AND a.deleted_at IS NOT NULL AND t.deleted_at IS NULL
           AND t.occurred_on BETWEEN $2 AND $3",
    )
    .bind(company_id)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?;
    let mut moved_months: HashMap<Uuid, BTreeSet<NaiveDate>> = HashMap::new();
    for (account_id, month) in moved {
        moved_months.entry(account_id).or_default().insert(month);
    }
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
                        moved_months: moved_months.remove(&id).unwrap_or_default(),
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

#[async_trait]
impl MonthCloseRepository for PgMonthCloseRepository {
    async fn record(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<MonthsRecord, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let record = MonthsRecord {
            accounts: month_accounts(&mut tx, company_id, from, to).await?,
            account_closes: account_closes(&mut tx, company_id, from).await?,
            month_closes: month_closes(&mut tx, company_id, from).await?,
        };
        tx.commit().await?;
        Ok(record)
    }
}

#[cfg(test)]
mod tests;
