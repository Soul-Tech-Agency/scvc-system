use chrono::Utc;
use chrono_tz::America::Sao_Paulo;
use shared_kernel::Actor;
use uuid::Uuid;

use super::{DAY, Job, certificate_expiry};

/// The hour and minute in Brasília the job runs, away from the day's peak and after the
/// expired documents.
const RUNS_AT_HOUR: u32 = 3;
const RUNS_AT_MINUTE: u32 = 30;

/// The daily "Expired statements" job (ADR 0045 D5, R2.4, R2.9 F6): purges the bank statements
/// whose retention ended, as `System`, under the job's advisory lock.
pub fn job() -> Job {
    Job::new(
        "expired_statements",
        certificate_expiry::until_next_at(Utc::now(), RUNS_AT_HOUR, RUNS_AT_MINUTE),
        DAY,
        |pool, request_id| {
            Box::pin(async move {
                let actor = Actor::system(request_id, Uuid::nil());
                let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
                let report = finance::purge_expired_statements(&pool, &actor, today).await?;
                Ok(report.purged)
            })
        },
    )
}
