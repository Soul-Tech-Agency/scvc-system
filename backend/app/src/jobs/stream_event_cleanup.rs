use chrono::{DateTime, Utc};

use super::{DAY, Job, certificate_expiry};

const RUNS_AT_HOUR: u32 = 4;

pub fn job(now: DateTime<Utc>) -> Job {
    Job::new(
        "stream_event_cleanup",
        certificate_expiry::until_next_at(now, RUNS_AT_HOUR, 0),
        DAY,
        |pool, request_id| {
            Box::pin(async move {
                let counts = monitoring::prune_stream_events(pool, request_id).await?;
                Ok(counts
                    .iter()
                    .map(|count| usize::try_from(count.deleted + count.ips_erased).unwrap_or(0))
                    .sum())
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn runs_daily_at_four_in_brasilia() {
        let job = job("2026-11-25T06:00:00Z".parse().unwrap());

        assert_eq!(job.name, "stream_event_cleanup");
        assert_eq!(job.first_run_after, Duration::from_secs(60 * 60));
        assert_eq!(job.every, DAY);
    }
}
