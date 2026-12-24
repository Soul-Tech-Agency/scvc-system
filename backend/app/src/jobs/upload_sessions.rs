use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use shared_kernel::storage::FileStorage;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::{AFTER_STARTUP, Job};
use crate::gateways::staged_uploads::part_key;

const EVERY: Duration = Duration::from_secs(5 * 60);
const BATCH: i64 = 200;

pub fn job(file_storage: Arc<dyn FileStorage>) -> Job {
    Job::new(
        "upload_sessions",
        AFTER_STARTUP,
        EVERY,
        move |pool, _request_id| {
            let file_storage = file_storage.clone();
            Box::pin(async move {
                let swept = sweep(&pool, file_storage.as_ref(), BATCH).await?;
                Ok(swept.leases + swept.expired + swept.cleaned + swept.forgotten)
            })
        },
    )
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Swept {
    pub leases: usize,
    pub expired: usize,
    pub cleaned: usize,
    pub forgotten: usize,
}

/// ADR 0029 D7: ends the leases run out, expires the uploads past their deadline, deletes the
/// parts of the ended ones, and forgets those cleaned a week ago.
pub async fn sweep(
    pool: &PgPool,
    file_storage: &dyn FileStorage,
    batch: i64,
) -> Result<Swept, UseCaseError> {
    Ok(Swept {
        leases: in_batches(pool, END_LEASES, batch).await?,
        expired: in_batches(pool, EXPIRE, batch).await?,
        cleaned: clean(pool, file_storage, batch).await?,
        forgotten: in_batches(pool, FORGET, batch).await?,
    })
}

const END_LEASES: &str = "UPDATE upload.sessions s
     SET state = 'complete', lease_id = NULL, leased_until = NULL
     FROM (SELECT id FROM upload.sessions
           WHERE state = 'claimed' AND leased_until < now()
           ORDER BY leased_until LIMIT $1 FOR UPDATE SKIP LOCKED) b
     WHERE s.id = b.id AND s.state = 'claimed' AND s.leased_until < now()";

const EXPIRE: &str = "UPDATE upload.sessions s
     SET state = 'expired', ended_at = now()
     FROM (SELECT id FROM upload.sessions
           WHERE state IN ('open', 'complete') AND expires_at < now()
           ORDER BY expires_at LIMIT $1 FOR UPDATE SKIP LOCKED) b
     WHERE s.id = b.id AND s.state IN ('open', 'complete') AND s.expires_at < now()";

const TO_CLEAN: &str = "SELECT id, company_id, parts_total, ended_at FROM upload.sessions
     WHERE ended_at IS NOT NULL AND cleaned_at IS NULL
       AND ended_at < now() - interval '2 minutes'
       AND (ended_at, id) > ($2, $3)
     ORDER BY ended_at, id LIMIT $1";

const FORGET: &str = "DELETE FROM upload.sessions s
     USING (SELECT id FROM upload.sessions
            WHERE cleaned_at IS NOT NULL AND cleaned_at < now() - interval '7 days'
            ORDER BY cleaned_at LIMIT $1 FOR UPDATE SKIP LOCKED) b
     WHERE s.id = b.id AND s.cleaned_at IS NOT NULL
       AND s.cleaned_at < now() - interval '7 days'";

fn database(error: sqlx::Error) -> UseCaseError {
    RepositoryError::from(error).into()
}

async fn in_batches(
    pool: &PgPool,
    statement: &'static str,
    batch: i64,
) -> Result<usize, UseCaseError> {
    let mut total = 0;
    loop {
        let changed = sqlx::query(statement)
            .bind(batch)
            .execute(pool)
            .await
            .map_err(database)?
            .rows_affected();
        total += usize::try_from(changed).unwrap_or(usize::MAX);
        if changed < batch.unsigned_abs() {
            return Ok(total);
        }
    }
}

async fn clean(
    pool: &PgPool,
    file_storage: &dyn FileStorage,
    batch: i64,
) -> Result<usize, UseCaseError> {
    let mut after = (DateTime::<Utc>::UNIX_EPOCH, Uuid::nil());
    let mut cleaned = 0;
    let mut kept = 0;
    loop {
        let ended: Vec<(Uuid, Uuid, i32, DateTime<Utc>)> = sqlx::query_as(TO_CLEAN)
            .bind(batch)
            .bind(after.0)
            .bind(after.1)
            .fetch_all(pool)
            .await
            .map_err(database)?;
        let Some((last, _, _, last_ended_at)) = ended.last() else {
            break;
        };
        after = (*last_ended_at, *last);
        for (id, company_id, parts_total, _) in ended {
            if let Err(error) = delete_parts(file_storage, company_id, id, parts_total).await {
                tracing::warn!(error = %error, "the parts of an ended upload were not deleted");
                kept += 1;
                continue;
            }
            sqlx::query(
                "UPDATE upload.sessions SET cleaned_at = now()
                 WHERE id = $1 AND ended_at IS NOT NULL AND cleaned_at IS NULL",
            )
            .bind(id)
            .execute(pool)
            .await
            .map_err(database)?;
            cleaned += 1;
        }
    }
    if kept > 0 {
        tracing::error!(kept, "ended uploads keep their parts until the next run");
    }
    Ok(cleaned)
}

/// Every key the upload may have written: its parts, and an object left before its row.
async fn delete_parts(
    file_storage: &dyn FileStorage,
    company_id: Uuid,
    id: Uuid,
    parts_total: i32,
) -> Result<(), UseCaseError> {
    for number in 1..=parts_total {
        file_storage
            .delete(&part_key(company_id, id, number))
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
