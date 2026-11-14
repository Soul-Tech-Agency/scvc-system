use chrono::{DateTime, Utc};

use super::{AFTER_STARTUP, DAY, Job, RunFuture, certificate_expiry::until_next_at};

const RUNS_AT_HOUR: u32 = 0;
const RUNS_AT_MINUTE: u32 = 5;

fn run(pool: sqlx::PgPool, request_id: Option<uuid::Uuid>) -> RunFuture {
    Box::pin(async move {
        let finance =
            std::sync::Arc::new(crate::adapters::FinanceSalaryDirectory::new(pool.clone()));
        let companies =
            std::sync::Arc::new(crate::adapters::PartyCompanyDirectory::new(pool.clone()));
        let counts = staff::launch_salaries(pool, finance, companies, request_id).await?;
        tracing::info!(
            companies = counts.companies,
            employees = counts.employees,
            launched = counts.launched,
            retried = counts.retried,
            skipped_paid = counts.skipped_paid,
            ensured_on_settlement = counts.ensured_on_settlement,
            failed = counts.failed,
            "salary launches"
        );
        Ok(counts.launched + counts.retried)
    })
}

/// The daily run at 00:05 Brasília time (ADR 0015, Decision 4).
pub fn daily(now: DateTime<Utc>) -> Job {
    Job::new(
        "salary_launch",
        until_next_at(now, RUNS_AT_HOUR, RUNS_AT_MINUTE),
        DAY,
        run,
    )
}

/// One run a minute after startup, under its own lock, so a deploy or a downtime across
/// 00:05 never skips a day. The launches are idempotent, so the two runs never conflict.
pub fn at_startup() -> Job {
    Job::new("salary_launch_startup", AFTER_STARTUP, DAY, run).once()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sqlx::PgPool;

    use super::super::{Outcome, run_once};
    use super::*;

    #[sqlx::test]
    async fn both_salary_jobs_run_through_the_lock_and_the_usecase(pool: PgPool) {
        staff::migrate(&pool).await.unwrap();

        let daily = run_once(&pool, &daily(chrono::Utc::now())).await;
        let at_startup = run_once(&pool, &at_startup()).await;

        assert_eq!(daily, Outcome::Ran(0));
        assert_eq!(at_startup, Outcome::Ran(0));
    }

    #[test]
    fn the_daily_run_waits_for_five_past_midnight_in_brasilia() {
        let job = daily("2026-11-05T12:00:00Z".parse().unwrap());

        assert_eq!(job.name, "salary_launch");
        assert_eq!(job.first_run_after, Duration::from_secs(15 * 3600 + 5 * 60));
        assert_eq!(job.every, DAY);
    }

    #[test]
    fn the_startup_run_happens_once() {
        let job = at_startup();

        assert_eq!(job.first_run_after, AFTER_STARTUP);
        assert!(job.once);
    }
}
