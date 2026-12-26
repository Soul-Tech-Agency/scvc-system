use std::sync::Arc;

use chrono::Utc;
use chrono_tz::America::Sao_Paulo;
use shared_kernel::{Actor, RunFailures};
use uuid::Uuid;

use super::{DAY, Job, certificate_expiry};

/// The hour in Brasília the job runs, away from the day's peak.
const RUNS_AT_HOUR: u32 = 3;

/// The daily "Expired documents" job (ADR 0016 Decision 4): purges the finance documents whose
/// retention ended, as `System`, under the job's advisory lock.
pub fn job(file_storage: Arc<dyn shared_kernel::storage::FileStorage>) -> Job {
    Job::new(
        "expired_documents",
        certificate_expiry::until_next_at(Utc::now(), RUNS_AT_HOUR, 0),
        DAY,
        move |pool, request_id| {
            let file_storage = file_storage.clone();
            Box::pin(async move {
                let actor = Actor::system(request_id, Uuid::nil());
                let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
                let report =
                    finance::purge_expired_documents(&pool, file_storage, &actor, today).await?;
                RunFailures::check(report.failures)?;
                Ok(report.purged + report.objects_retried)
            })
        },
    )
}
