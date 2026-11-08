use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Days, TimeZone, Utc};
use chrono_tz::America::Sao_Paulo;

use super::{DAY, Job};
use crate::adapters::PartyCompanyDirectory;

const RUNS_AT_HOUR: u32 = 8;

pub fn job(now: DateTime<Utc>) -> Job {
    Job::new(
        "certificate_expiry",
        until_next(now, RUNS_AT_HOUR),
        DAY,
        |pool, request_id| {
            let companies = Arc::new(PartyCompanyDirectory::new(pool.clone()));
            Box::pin(fiscal::alert_expiring_certificates(
                pool, companies, request_id,
            ))
        },
    )
}

fn until_next(now: DateTime<Utc>, hour: u32) -> Duration {
    until_next_at(now, hour, 0)
}

/// The time until the next `hour:minute` in Brasília.
pub(super) fn until_next_at(now: DateTime<Utc>, hour: u32, minute: u32) -> Duration {
    let today = now.with_timezone(&Sao_Paulo).date_naive();
    [Some(today), today.checked_add_days(Days::new(1))]
        .into_iter()
        .flatten()
        .filter_map(|date| date.and_hms_opt(hour, minute, 0))
        .filter_map(|time| Sao_Paulo.from_local_datetime(&time).earliest())
        .map(|time| time.with_timezone(&Utc))
        .find(|time| *time > now)
        .and_then(|time| (time - now).to_std().ok())
        .unwrap_or(DAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    #[test]
    fn before_eight_in_brasilia_it_waits_until_eight_the_same_day() {
        assert_eq!(
            until_next(utc("2026-10-15T09:30:00Z"), 8),
            Duration::from_secs(90 * 60)
        );
    }

    #[test]
    fn after_eight_in_brasilia_it_waits_until_eight_the_next_day() {
        assert_eq!(
            until_next(utc("2026-10-15T12:00:00Z"), 8),
            Duration::from_secs(23 * 60 * 60)
        );
    }

    #[test]
    fn late_at_night_in_brasilia_is_already_the_next_day_in_utc() {
        assert_eq!(
            until_next(utc("2026-10-16T01:00:00Z"), 8),
            Duration::from_secs(10 * 60 * 60)
        );
    }

    #[test]
    fn at_eight_exactly_the_next_run_is_the_next_day() {
        assert_eq!(until_next(utc("2026-10-15T11:00:00Z"), 8), DAY);
    }

    #[test]
    fn the_job_runs_daily() {
        let job = job(utc("2026-10-15T09:30:00Z"));

        assert_eq!(job.name, "certificate_expiry");
        assert_eq!(job.first_run_after, Duration::from_secs(90 * 60));
        assert_eq!(job.every, DAY);
    }
}
