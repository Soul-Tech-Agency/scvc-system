use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::period_lock::hold_periods;
use shared_kernel::{RepositoryError, contention, outbox};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::credit_card_repository::{bill_figure, hold_bill_to_close};
use super::month_close_repository::{
    hold_month_close_keys, insert_month_close, live_month_close, open_required_accounts,
    share_company_key,
};
use super::{conflict, corrupt};
use crate::application::repositories::traits::month_close_repository::NewMonthClose;
use crate::application::repositories::traits::period_close_repository::{
    AccountReopen, CloseSettings, CloseSettingsChange, CloseSnapshot, CloseWrite, MonthCloseIntent,
    NewAccountClose, PeriodCloseRef, PeriodCloseRepository, ReopenSet, ReopenWrite, SettingsWrite,
    StatementStamp,
};
use crate::enterprise::entities::bank_statement::last_day;
use crate::enterprise::statement::close_check::ComparedSource;
use crate::enterprise::statement::month_close::MonthCloseCause;
use crate::enterprise::statement::reconcile::Exclusion;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::statement_mode::StatementMode;

pub struct PgPeriodCloseRepository {
    pool: PgPool,
}

impl PgPeriodCloseRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

const LOCK_TIMEOUT: &str = "SET LOCAL lock_timeout = '10s'";

async fn begin(pool: &PgPool) -> Result<Transaction<'static, Postgres>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query(LOCK_TIMEOUT).execute(&mut *tx).await?;
    Ok(tx)
}

fn mode(text: Option<String>) -> Result<Option<StatementMode>, RepositoryError> {
    text.as_deref()
        .map(str::parse::<StatementMode>)
        .transpose()
        .map_err(corrupt)
}

async fn lock_account(
    conn: &mut PgConnection,
    company_id: Uuid,
    account_id: Uuid,
) -> Result<Option<String>, RepositoryError> {
    sqlx::query_scalar(
        "SELECT kind FROM finance.accounts
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
         FOR NO KEY UPDATE",
    )
    .bind(account_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| contention(error.into()))
}

async fn settings_row(
    conn: &mut PgConnection,
    company_id: Uuid,
    account_id: Uuid,
) -> Result<Option<(String, Option<NaiveDate>, i64)>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT statement_mode, first_close_month, version
         FROM finance.account_close_settings
         WHERE company_id = $1 AND account_id = $2",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_optional(&mut *conn)
    .await?)
}

async fn has_live_close(
    conn: &mut PgConnection,
    company_id: Uuid,
    account_id: Uuid,
    month: Option<NaiveDate>,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM finance.account_period_closes
           WHERE company_id = $1 AND account_id = $2 AND reopened_at IS NULL
             AND ($3::date IS NULL OR month = $3)
         )",
    )
    .bind(company_id)
    .bind(account_id)
    .bind(month)
    .fetch_one(&mut *conn)
    .await?)
}

pub(crate) async fn current_snapshot(
    conn: &mut PgConnection,
    company_id: Uuid,
    account_id: Uuid,
    kind: &str,
    month: NaiveDate,
) -> Result<CloseSnapshot, RepositoryError> {
    let kind = kind.parse::<AccountKind>().map_err(corrupt)?;
    let settings = settings_row(conn, company_id, account_id).await?;
    let (setting, first_close_month) = match settings {
        Some((text, first, _)) => (mode(Some(text))?, first),
        None => (None, None),
    };
    let previous = month.checked_sub_months(chrono::Months::new(1));
    let previous_closed = match previous {
        Some(previous) => has_live_close(conn, company_id, account_id, Some(previous)).await?,
        None => false,
    };
    let statement: Option<(Uuid, i64, Vec<u8>)> = sqlx::query_as(
        "SELECT s.id, s.version, f.sha256
         FROM finance.bank_statements s
         JOIN finance.bank_statement_files f ON f.id = s.file_id AND f.company_id = s.company_id
         WHERE s.company_id = $1 AND s.account_id = $2 AND s.month = $3",
    )
    .bind(company_id)
    .bind(account_id)
    .bind(month)
    .fetch_optional(&mut *conn)
    .await?;
    let statement = statement
        .map(|(id, version, sha256)| {
            sha256
                .try_into()
                .map(|sha256| StatementStamp {
                    id,
                    version,
                    sha256,
                })
                .map_err(|_| {
                    RepositoryError::Unexpected("a statement sha256 is not 32 bytes".into())
                })
        })
        .transpose()?;
    let entries: Vec<(Uuid, NaiveDate, i64)> = sqlx::query_as(
        "SELECT id, occurred_on,
                CASE WHEN direction = 'in' THEN amount ELSE -amount END AS amount
         FROM finance.transactions
         WHERE company_id = $1 AND account_id = $2 AND deleted_at IS NULL
           AND occurred_on BETWEEN $3 AND $4
         ORDER BY id",
    )
    .bind(company_id)
    .bind(account_id)
    .bind(month)
    .bind(last_day(month))
    .fetch_all(&mut *conn)
    .await?;
    let (manual_matches, exclusions) = match &statement {
        Some(stamp) => {
            let matches: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM finance.statement_matches
                 WHERE company_id = $1 AND statement_id = $2
                 ORDER BY id",
            )
            .bind(company_id)
            .bind(stamp.id)
            .fetch_all(&mut *conn)
            .await?;
            let pairs: Vec<(Uuid, Uuid)> = sqlx::query_as(
                "SELECT line_id, transaction_id FROM finance.statement_auto_exclusions
                 WHERE company_id = $1 AND statement_id = $2
                 ORDER BY line_id, transaction_id",
            )
            .bind(company_id)
            .bind(stamp.id)
            .fetch_all(&mut *conn)
            .await?;
            (
                matches,
                pairs
                    .into_iter()
                    .map(|(line_id, transaction_id)| Exclusion {
                        line_id,
                        transaction_id,
                    })
                    .collect(),
            )
        }
        None => (Vec::new(), Vec::new()),
    };
    let system_balance: Option<i64> = sqlx::query_scalar(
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
    .bind(last_day(month))
    .fetch_optional(&mut *conn)
    .await?;
    Ok(CloseSnapshot {
        statement_mode: StatementMode::of(kind, setting),
        first_close_month,
        previous_closed,
        statement,
        entries,
        manual_matches,
        exclusions,
        system_balance: system_balance.unwrap_or_default(),
    }
    .sorted())
}

async fn reopen_set_in(
    conn: &mut PgConnection,
    company_id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
) -> Result<ReopenSet, RepositoryError> {
    let account: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT id, month FROM finance.account_period_closes
         WHERE company_id = $1 AND account_id = $2 AND month >= $3 AND reopened_at IS NULL
         ORDER BY month",
    )
    .bind(company_id)
    .bind(account_id)
    .bind(month)
    .fetch_all(&mut *conn)
    .await?;
    let months: Vec<NaiveDate> = account.iter().map(|(_, month)| *month).collect();
    let company: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT id, month FROM finance.month_closes
         WHERE company_id = $1 AND month = ANY($2) AND reopened_at IS NULL
         ORDER BY month",
    )
    .bind(company_id)
    .bind(&months)
    .fetch_all(&mut *conn)
    .await?;
    let refs = |rows: Vec<(Uuid, NaiveDate)>| {
        rows.into_iter()
            .map(|(id, month)| PeriodCloseRef { id, month })
            .collect()
    };
    Ok(ReopenSet {
        account: refs(account),
        company: refs(company),
    })
}

#[async_trait]
impl PeriodCloseRepository for PgPeriodCloseRepository {
    async fn bill_figure(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<i64>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        bill_figure(&mut conn, company_id, account_id, month).await
    }

    async fn close_settings(
        &self,
        company_id: Uuid,
        account_id: Uuid,
    ) -> Result<CloseSettings, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let settings = settings_row(&mut conn, company_id, account_id).await?;
        let last_closed_month: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT max(month) FROM finance.account_period_closes
             WHERE company_id = $1 AND account_id = $2 AND reopened_at IS NULL",
        )
        .bind(company_id)
        .bind(account_id)
        .fetch_one(&mut *conn)
        .await?;
        Ok(match settings {
            Some((text, first_close_month, version)) => CloseSettings {
                statement_mode: mode(Some(text))?,
                first_close_month,
                version,
                last_closed_month,
            },
            None => CloseSettings {
                last_closed_month,
                ..CloseSettings::default()
            },
        })
    }

    async fn save_close_settings(
        &self,
        change: &CloseSettingsChange,
        action: &ActionPerformed,
    ) -> Result<SettingsWrite, RepositoryError> {
        let mut tx = begin(&self.pool).await?;
        share_company_key(&mut tx, change.company_id).await?;
        if lock_account(&mut tx, change.company_id, change.account_id)
            .await?
            .is_none()
        {
            return Err(conflict("accounts"));
        }
        if has_live_close(&mut tx, change.company_id, change.account_id, None).await? {
            tx.rollback().await?;
            return Ok(SettingsWrite::Closed);
        }
        if change.leaves_statement {
            let month: Option<NaiveDate> = sqlx::query_scalar(
                "SELECT max(month) FROM finance.bank_statements
                 WHERE company_id = $1 AND account_id = $2",
            )
            .bind(change.company_id)
            .bind(change.account_id)
            .fetch_one(&mut *tx)
            .await?;
            if let Some(month) = month {
                tx.rollback().await?;
                return Ok(SettingsWrite::Statement(month));
            }
        }
        let written = if change.version == 0 {
            sqlx::query(
                "INSERT INTO finance.account_close_settings
                   (account_id, company_id, statement_mode, first_close_month, version,
                    updated_by, updated_at)
                 VALUES ($1, $2, $3, $4, 1, $5, $6)
                 ON CONFLICT (account_id) DO NOTHING",
            )
            .bind(change.account_id)
            .bind(change.company_id)
            .bind(change.statement_mode.as_str())
            .bind(change.first_close_month)
            .bind(change.updated_by)
            .bind(change.updated_at)
            .execute(&mut *tx)
            .await?
        } else {
            sqlx::query(
                "UPDATE finance.account_close_settings
                 SET statement_mode = $3, first_close_month = $4, version = version + 1,
                     updated_by = $5, updated_at = $6
                 WHERE account_id = $1 AND company_id = $2 AND version = $7",
            )
            .bind(change.account_id)
            .bind(change.company_id)
            .bind(change.statement_mode.as_str())
            .bind(change.first_close_month)
            .bind(change.updated_by)
            .bind(change.updated_at)
            .bind(change.version)
            .execute(&mut *tx)
            .await?
        };
        if written.rows_affected() != 1 {
            return Err(conflict("account_close_settings"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(SettingsWrite::Saved)
    }

    async fn close_period(
        &self,
        close: &NewAccountClose,
        expected: &CloseSnapshot,
        month: &MonthCloseIntent,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<CloseWrite, RepositoryError> {
        let mut tx = begin(&self.pool).await?;
        hold_month_close_keys(&mut tx, close.company_id, close.month).await?;
        let printed = hold_bill_to_close(&mut tx, close.company_id, close.account_id, close.month)
            .await
            .map_err(contention)?;
        let Some(kind) = lock_account(&mut tx, close.company_id, close.account_id).await? else {
            return Err(conflict("accounts"));
        };
        if has_live_close(
            &mut tx,
            close.company_id,
            close.account_id,
            Some(close.month),
        )
        .await?
        {
            tx.rollback().await?;
            return Ok(CloseWrite::AlreadyClosed);
        }
        let current = current_snapshot(
            &mut tx,
            close.company_id,
            close.account_id,
            &kind,
            close.month,
        )
        .await?;
        let compared =
            (close.compared_source == ComparedSource::Bill).then_some(close.system_balance);
        if &current != expected || compared != printed {
            return Err(conflict("account_period_closes"));
        }
        let matched_lines = i32::try_from(close.matched_lines)
            .map_err(|_| RepositoryError::Unexpected("matched lines do not fit".into()))?;
        sqlx::query(
            "INSERT INTO finance.account_period_closes
               (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                compared_balance, compared_source, statement_id, statement_sha256, matched_lines)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(close.id)
        .bind(close.company_id)
        .bind(close.account_id)
        .bind(close.month)
        .bind(close.closed_by)
        .bind(close.closed_at)
        .bind(close.system_balance)
        .bind(close.compared_balance)
        .bind(close.compared_source.as_str())
        .bind(close.statement_id)
        .bind(close.statement_sha256.map(|sha256| sha256.to_vec()))
        .bind(matched_lines)
        .execute(&mut *tx)
        .await?;
        let month_closed = live_month_close(&mut tx, close.company_id, close.month)
            .await?
            .is_none()
            && open_required_accounts(&mut tx, close.company_id, close.month)
                .await?
                .is_empty();
        outbox::enqueue(&mut tx, action, events).await?;
        if month_closed {
            insert_month_close(
                &mut tx,
                &NewMonthClose {
                    id: month.id,
                    company_id: close.company_id,
                    month: close.month,
                    closed_by: close.closed_by,
                    closed_at: close.closed_at,
                },
                MonthCloseCause::LastAccount,
            )
            .await?;
            outbox::enqueue(&mut tx, &month.action, &month.events).await?;
        }
        tx.commit().await?;
        Ok(if month_closed {
            CloseWrite::ClosedWithMonth
        } else {
            CloseWrite::Closed
        })
    }

    async fn reopen_set(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        month: NaiveDate,
    ) -> Result<ReopenSet, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        reopen_set_in(&mut conn, company_id, account_id, month).await
    }

    async fn reopen_period(
        &self,
        reopen: &AccountReopen,
        expected: &ReopenSet,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<ReopenWrite, RepositoryError> {
        let mut tx = begin(&self.pool).await?;
        let keys: Vec<(Uuid, NaiveDate)> = expected
            .account
            .iter()
            .map(|close| (reopen.company_id, close.month))
            .collect();
        hold_periods(&mut tx, &keys).await?;
        if lock_account(&mut tx, reopen.company_id, reopen.account_id)
            .await?
            .is_none()
        {
            return Err(conflict("accounts"));
        }
        let current =
            reopen_set_in(&mut tx, reopen.company_id, reopen.account_id, reopen.month).await?;
        if !current.closes(reopen.month) {
            tx.rollback().await?;
            return Ok(ReopenWrite::NotClosed);
        }
        if &current != expected {
            return Err(conflict("account_period_closes"));
        }
        let ids: Vec<Uuid> = current.account.iter().map(|close| close.id).collect();
        let reopened = sqlx::query(
            "UPDATE finance.account_period_closes
             SET reopened_by = $4, reopened_at = $5, reopen_reason = $6,
                 reopen_cause = CASE WHEN month = $7 THEN 'account' ELSE 'earlier_account' END
             WHERE company_id = $1 AND account_id = $2 AND id = ANY($3) AND reopened_at IS NULL",
        )
        .bind(reopen.company_id)
        .bind(reopen.account_id)
        .bind(&ids)
        .bind(reopen.reopened_by)
        .bind(reopen.reopened_at)
        .bind(reopen.reason.as_str())
        .bind(reopen.month)
        .execute(&mut *tx)
        .await?;
        if reopened.rows_affected() != ids.len() as u64 {
            return Err(conflict("account_period_closes"));
        }
        let month_ids: Vec<Uuid> = current.company.iter().map(|close| close.id).collect();
        let months = sqlx::query(
            "UPDATE finance.month_closes
             SET reopened_by = $3, reopened_at = $4, reopen_reason = $5,
                 reopen_cause = 'account_reopen'
             WHERE company_id = $1 AND id = ANY($2) AND reopened_at IS NULL",
        )
        .bind(reopen.company_id)
        .bind(&month_ids)
        .bind(reopen.reopened_by)
        .bind(reopen.reopened_at)
        .bind(reopen.reason.as_str())
        .execute(&mut *tx)
        .await?;
        if months.rows_affected() != month_ids.len() as u64 {
            return Err(conflict("month_closes"));
        }
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(ReopenWrite::Reopened)
    }
}

#[cfg(test)]
mod tests;
