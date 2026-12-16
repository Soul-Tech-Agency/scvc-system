use chrono::{DateTime, Timelike, Utc};
use chrono_tz::America::Sao_Paulo;

use super::certificate_expiry::until_next_at;
use super::{AFTER_STARTUP, DAY, Job, RunFuture};

const RUNS_AT_HOUR: u32 = 7;
const QUIET_FROM_HOUR: u32 = 22;

fn run(pool: sqlx::PgPool, request_id: Option<uuid::Uuid>) -> RunFuture {
    Box::pin(weighing::summarize_scale_auto_reversals(pool, request_id))
}

fn catches_up_at(now: DateTime<Utc>) -> bool {
    (RUNS_AT_HOUR..QUIET_FROM_HOUR).contains(&now.with_timezone(&Sao_Paulo).hour())
}

pub fn job(now: DateTime<Utc>) -> Job {
    Job::new(
        "scale_auto_reversal_summaries",
        until_next_at(now, RUNS_AT_HOUR, 0),
        DAY,
        run,
    )
}

pub fn at_startup() -> Job {
    Job::new(
        "scale_auto_reversal_summaries_startup",
        AFTER_STARTUP,
        DAY,
        |pool, request_id| {
            if catches_up_at(Utc::now()) {
                run(pool, request_id)
            } else {
                Box::pin(async { Ok(0) })
            }
        },
    )
    .once()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn utc(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    #[test]
    fn the_job_runs_daily_at_seven_in_brasilia() {
        let job = job(utc("2026-12-14T09:30:00Z"));

        assert_eq!(job.name, "scale_auto_reversal_summaries");
        assert_eq!(job.first_run_after, Duration::from_secs(30 * 60));
        assert_eq!(job.every, DAY);
    }

    #[test]
    fn a_startup_between_seven_and_ten_at_night_in_brasilia_catches_up_the_summary_once() {
        let job = at_startup();

        assert_eq!(job.name, "scale_auto_reversal_summaries_startup");
        assert_eq!(job.first_run_after, AFTER_STARTUP);
        assert!(job.once);
        assert!(catches_up_at(utc("2026-12-14T10:00:00Z")));
        assert!(catches_up_at(utc("2026-12-15T00:59:00Z")));
    }

    #[test]
    fn a_startup_before_seven_in_brasilia_leaves_the_summary_to_the_daily_run() {
        assert!(!catches_up_at(utc("2026-12-14T09:59:00Z")));
        assert!(!catches_up_at(utc("2026-12-14T03:00:00Z")));
    }

    #[test]
    fn a_startup_from_ten_at_night_in_brasilia_leaves_the_summary_to_the_daily_run() {
        assert!(!catches_up_at(utc("2026-12-15T01:00:00Z")));
        assert!(!catches_up_at(utc("2026-12-15T02:59:00Z")));
    }
}
