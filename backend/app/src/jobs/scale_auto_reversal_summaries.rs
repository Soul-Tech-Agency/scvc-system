use chrono::{DateTime, Utc};

use super::certificate_expiry::until_next_at;
use super::{DAY, Job};

const RUNS_AT_HOUR: u32 = 7;

pub fn job(now: DateTime<Utc>) -> Job {
    Job::new(
        "scale_auto_reversal_summaries",
        until_next_at(now, RUNS_AT_HOUR, 0),
        DAY,
        |pool, request_id| Box::pin(weighing::summarize_scale_auto_reversals(pool, request_id)),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_job_runs_daily_at_seven_in_brasilia() {
        let job = job("2026-12-14T09:30:00Z".parse().unwrap());

        assert_eq!(job.name, "scale_auto_reversal_summaries");
        assert_eq!(job.first_run_after, Duration::from_secs(30 * 60));
        assert_eq!(job.every, DAY);
    }
}
