//! The presence report of a sent ticket (ADR 0006 Decision 16, ADR 0008): its body and
//! the bounds the app checks before it sends a time.

use chrono::{DateTime, Datelike, FixedOffset, SecondsFormat, Utc};
use chrono_tz::Tz;
use serde_json::{Value, json};

/// The server clamps a clock up to this much ahead and checks `removed_at_scale_at`
/// against `observed_at` with the same tolerance (ADR 0008, the body).
pub const CLOCK_TOLERANCE_MINUTES: i64 = 5;
/// How long a `Deleted` mark on a ticket that is still present stays "suspeito".
pub const SUSPECT_MINUTES: i64 = 10;

/// A time with a default or sentinel year (0001, 9999) is never sent.
pub fn sane(at: &DateTime<FixedOffset>) -> bool {
    (2..9999).contains(&at.year())
}

/// The PC's clock now, with the offset of the setup's zone. `None` when the clock reads
/// a sentinel year: nothing is sent and the next cycle tries again.
pub fn observed_now(now: DateTime<Utc>, zone: Tz) -> Option<DateTime<FixedOffset>> {
    let at = now.with_timezone(&zone).fixed_offset();
    sane(&at).then_some(at)
}

/// `removed_at_scale_at` when it is valid, else `None` and the field is left out: not a
/// sentinel year, not later than `observed_at` plus the tolerance, not earlier than the
/// ticket's first accepted send.
pub fn removed_at_to_send(
    removed_at: Option<DateTime<FixedOffset>>,
    observed_at: DateTime<FixedOffset>,
    first_sent_at: Option<DateTime<Utc>>,
) -> Option<DateTime<FixedOffset>> {
    let at = removed_at?;
    let tolerance = chrono::Duration::minutes(CLOCK_TOLERANCE_MINUTES);
    let ok =
        sane(&at) && at <= observed_at + tolerance && first_sent_at.is_none_or(|first| at >= first);
    ok.then_some(at)
}

/// The server's rule for `external_id` in the path (ADR 0008): 1 to 200 characters,
/// none of them a control character (U+0000 to U+001F, U+007F).
pub fn external_id_ok(external_id: &str) -> bool {
    let count = external_id.chars().count();
    (1..=200).contains(&count)
        && !external_id
            .chars()
            .any(|c| matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}'))
}

pub fn format_time(at: &DateTime<FixedOffset>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, false)
}

pub fn parse_time(raw: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(raw).ok()
}

pub fn body(
    present: bool,
    observed_at: &DateTime<FixedOffset>,
    removed_at: Option<&DateTime<FixedOffset>>,
) -> Value {
    let mut body = json!({ "present": present, "observed_at": format_time(observed_at) });
    if let (false, Some(at)) = (present, removed_at) {
        body["removed_at_scale_at"] = Value::String(format_time(at));
    }
    body
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn brt(h: u32, m: u32) -> DateTime<FixedOffset> {
        FixedOffset::west_opt(3 * 3600)
            .unwrap()
            .with_ymd_and_hms(2026, 10, 29, h, m, 0)
            .unwrap()
    }

    #[test]
    fn a_sentinel_year_is_never_sent() {
        let first = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(1, 1, 1, 0, 0, 0)
            .unwrap();
        let last = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(9999, 12, 31, 0, 0, 0)
            .unwrap();
        assert!(!sane(&first) && !sane(&last) && sane(&brt(14, 0)));
        assert_eq!(removed_at_to_send(Some(first), brt(14, 0), None), None);
    }

    #[test]
    fn removed_at_is_left_out_outside_its_bounds() {
        let observed = brt(14, 20);
        let first_sent = Some(brt(10, 0).with_timezone(&Utc));
        assert_eq!(
            removed_at_to_send(Some(brt(14, 18)), observed, first_sent),
            Some(brt(14, 18))
        );
        assert_eq!(
            removed_at_to_send(Some(brt(14, 25)), observed, first_sent),
            Some(brt(14, 25)),
            "5 minutes of tolerance"
        );
        assert_eq!(
            removed_at_to_send(Some(brt(14, 26)), observed, first_sent),
            None
        );
        assert_eq!(
            removed_at_to_send(Some(brt(9, 59)), observed, first_sent),
            None
        );
        assert_eq!(removed_at_to_send(None, observed, first_sent), None);
    }

    #[test]
    fn the_body_carries_offsets_and_no_removal_time_when_present() {
        let b = body(false, &brt(14, 20), Some(&brt(14, 18)));
        assert_eq!(
            b,
            json!({"present": false, "observed_at": "2026-10-29T14:20:00.000-03:00",
                   "removed_at_scale_at": "2026-10-29T14:18:00.000-03:00"})
        );
        let b = body(true, &brt(14, 20), Some(&brt(14, 18)));
        assert_eq!(
            b,
            json!({"present": true, "observed_at": "2026-10-29T14:20:00.000-03:00"})
        );
    }

    #[test]
    fn observed_now_uses_the_setup_zone() {
        let now = Utc.with_ymd_and_hms(2026, 10, 29, 17, 20, 5).unwrap();
        let at = observed_now(now, crate::DEFAULT_TIME_ZONE).unwrap();
        assert_eq!(format_time(&at), "2026-10-29T14:20:05.000-03:00");
    }
}
