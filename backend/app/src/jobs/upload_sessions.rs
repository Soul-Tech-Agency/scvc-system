use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Utc};
use shared_kernel::storage::FileStorage;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::{AFTER_STARTUP, Job};
use crate::gateways::staged_uploads::part_key;
use crate::middleware::upload_meter::{METER, TargetRoute, UploadMeter};

const EVERY: Duration = Duration::from_secs(5 * 60);
const BATCH: i64 = 200;
const FAILURES_IN_A_ROW: usize = 5;

/// The ended upload the cleanup tried last, by the order it takes them.
type Cursor = (DateTime<Utc>, Uuid);

const FROM_THE_START: Cursor = (DateTime::UNIX_EPOCH, Uuid::nil());

/// The cleanup's cursor lives as long as the job: a restart begins again from the oldest.
pub fn job(file_storage: Arc<dyn FileStorage>) -> Job {
    let cursor = Arc::new(Mutex::new(FROM_THE_START));
    Job::new(
        "upload_sessions",
        AFTER_STARTUP,
        EVERY,
        move |pool, _request_id| {
            let file_storage = file_storage.clone();
            let cursor = cursor.clone();
            Box::pin(async move {
                let mut after = *cursor.lock().unwrap_or_else(PoisonError::into_inner);
                let swept = sweep(&pool, file_storage.as_ref(), BATCH, &mut after).await;
                *cursor.lock().unwrap_or_else(PoisonError::into_inner) = after;
                if let Err(error) = report(&pool, &METER).await {
                    tracing::error!(error = %error, "the upload part pool line was not written");
                }
                let swept = swept?;
                Ok(swept.leases + swept.expired + swept.cleaned + swept.forgotten)
            })
        },
    )
    .external()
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
    after: &mut Cursor,
) -> Result<Swept, UseCaseError> {
    Ok(Swept {
        leases: in_batches(pool, END_LEASES, batch).await?,
        expired: in_batches(pool, EXPIRE, batch).await?,
        cleaned: clean(pool, file_storage, batch, after).await?,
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

const SESSIONS_OF_WINDOW: &str = "SELECT
       count(*) FILTER (WHERE created_at > since) AS opened,
       count(*) FILTER (WHERE state = 'settled' AND ended_at > since) AS settled,
       count(*) FILTER (WHERE state = 'expired' AND ended_at > since) AS expired,
       count(*) FILTER (WHERE state = 'failed' AND ended_at > since) AS failed,
       COALESCE(sum(size_bytes) FILTER (WHERE cleaned_at IS NULL), 0)::bigint AS staged_bytes,
       COALESCE(sum(size_bytes) FILTER (WHERE cleaned_at IS NULL AND state = 'settled'), 0)::bigint
         AS settled_bytes
     FROM upload.sessions, (SELECT now() - make_interval(secs => $1) AS since) line
     WHERE cleaned_at IS NULL OR cleaned_at > since";

/// The line the part pool is rated by (ADR 0029 D6): counts and sizes only.
async fn report(pool: &PgPool, meter: &UploadMeter) -> Result<(), UseCaseError> {
    let window = meter.take_window(EVERY);
    let (opened, settled, expired, failed, staged_bytes, settled_bytes): (
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(SESSIONS_OF_WINDOW)
        .bind(window.lasted.as_secs_f64())
        .fetch_one(pool)
        .await
        .map_err(database)?;
    tracing::info!(
        peak_in_flight = window.peak,
        busy = window.busy,
        parts = window.parts,
        opened,
        settled,
        expired,
        failed,
        staged_bytes,
        settled_bytes,
        file_documents = window.single_requests(TargetRoute::Documents),
        file_document_replace = window.single_requests(TargetRoute::DocumentReplace),
        file_contracts = window.single_requests(TargetRoute::ContractAttachments),
        file_partner_contracts = window.single_requests(TargetRoute::PartnerContractAttachments),
        file_service_contracts = window.single_requests(TargetRoute::ServiceContractAttachments),
        file_payroll_runs = window.single_requests(TargetRoute::PayrollRunDocuments),
        file_observations = window.single_requests(TargetRoute::ObservationAttachments),
        "upload part pool"
    );
    Ok(())
}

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

/// Deletes the parts of the ended uploads that come after the cursor. Failures in a row mean the
/// storage is down: the run stops there, and the next one begins after the last one tried, so
/// those that always fail don't hold the others. A run that reaches the end sends the cursor back
/// to the start.
async fn clean(
    pool: &PgPool,
    file_storage: &dyn FileStorage,
    batch: i64,
    after: &mut Cursor,
) -> Result<usize, UseCaseError> {
    let mut cleaned = 0;
    let mut kept = 0;
    let mut in_a_row = 0;
    'sweep: loop {
        let ended: Vec<(Uuid, Uuid, i32, DateTime<Utc>)> = sqlx::query_as(TO_CLEAN)
            .bind(batch)
            .bind(after.0)
            .bind(after.1)
            .fetch_all(pool)
            .await
            .map_err(database)?;
        if ended.is_empty() {
            *after = FROM_THE_START;
            break;
        }
        for (id, company_id, parts_total, ended_at) in ended {
            *after = (ended_at, id);
            if let Err(error) = delete_parts(file_storage, company_id, id, parts_total).await {
                tracing::warn!(error = %error, "the parts of an ended upload were not deleted");
                kept += 1;
                in_a_row += 1;
                if in_a_row == FAILURES_IN_A_ROW {
                    break 'sweep;
                }
                continue;
            }
            in_a_row = 0;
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
