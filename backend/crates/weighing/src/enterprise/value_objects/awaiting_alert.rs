use chrono::{DateTime, Duration, TimeZone, Timelike, Utc};
use chrono_tz::America::Sao_Paulo;

pub const CEILING: i64 = 20;
pub const SUMMARY_ABOVE: usize = 3;
pub const MAX_LISTED_PRODUCTS: usize = 10;

const CEILING_WINDOW: Duration = Duration::minutes(60);
const CATCH_UP_QUIET: Duration = Duration::minutes(10);
const CATCH_UP_CAP: Duration = Duration::hours(2);
const CATCH_UP_SUMMARY_GAP: Duration = Duration::minutes(10);
const QUIET_FROM: u32 = 22;
const QUIET_UNTIL: u32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AwaitingAlertMode {
    Hourly,
    Immediate,
}

text_enum!(AwaitingAlertMode, "alert_mode", "Modo de aviso inválido.", {
    Hourly => "hourly",
    Immediate => "immediate",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlertStatus {
    Held,
    Sent,
    Dropped,
}

text_enum!(AlertStatus, "alert_status", "Situação do aviso inválida.", {
    Held => "held",
    Sent => "sent",
    Dropped => "dropped",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlertReason {
    Immediate,
    CatchUp,
    Night,
    Ceiling,
}

text_enum!(AlertReason, "alert_reason", "Motivo do aviso inválido.", {
    Immediate => "immediate",
    CatchUp => "catch_up",
    Night => "night",
    Ceiling => "ceiling",
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement {
    Send,
    Hold {
        reason: AlertReason,
        catch_up_id: Option<String>,
        due_at: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertContext {
    pub immediate_in_window: i64,
    pub open_batch_since: Option<DateTime<Utc>>,
}

pub fn ceiling_window_start(now: DateTime<Utc>) -> DateTime<Utc> {
    now - CEILING_WINDOW
}

pub fn in_quiet_hours(at: DateTime<Utc>) -> bool {
    let hour = at.with_timezone(&Sao_Paulo).hour();
    !(QUIET_UNTIL..QUIET_FROM).contains(&hour)
}

pub fn next_morning(now: DateTime<Utc>) -> DateTime<Utc> {
    let local = now.with_timezone(&Sao_Paulo);
    let mut date = local.date_naive();
    if local.hour() >= QUIET_UNTIL {
        date = date.succ_opt().unwrap_or(date);
    }
    date.and_hms_opt(QUIET_UNTIL, 0, 0)
        .and_then(|morning| Sao_Paulo.from_local_datetime(&morning).earliest())
        .map_or(now + Duration::hours(1), |morning| morning.to_utc())
}

pub fn is_morning(at: DateTime<Utc>) -> bool {
    let local = at.with_timezone(&Sao_Paulo);
    local.hour() == QUIET_UNTIL
        && local.minute() == 0
        && local.second() == 0
        && local.nanosecond() == 0
}

pub fn hour_start(at: DateTime<Utc>) -> DateTime<Utc> {
    at.with_minute(0)
        .and_then(|at| at.with_second(0))
        .and_then(|at| at.with_nanosecond(0))
        .unwrap_or(at)
}

pub fn next_hour(now: DateTime<Utc>) -> DateTime<Utc> {
    hour_start(now) + Duration::hours(1)
}

pub fn catch_up_due(now: DateTime<Utc>, open_batch_since: Option<DateTime<Utc>>) -> DateTime<Utc> {
    let first = open_batch_since.unwrap_or(now);
    (now + CATCH_UP_QUIET).min(first + CATCH_UP_CAP)
}

pub fn catch_up_summary_gap_start(now: DateTime<Utc>) -> DateTime<Utc> {
    now - CATCH_UP_SUMMARY_GAP
}

pub fn next_catch_up_summary(
    now: DateTime<Utc>,
    last_catch_up_summary_at: Option<DateTime<Utc>>,
) -> Option<DateTime<Utc>> {
    last_catch_up_summary_at
        .map(|last| last + CATCH_UP_SUMMARY_GAP)
        .filter(|next| *next > now)
}

pub fn place(now: DateTime<Utc>, catch_up_id: Option<&str>, context: AlertContext) -> Placement {
    if let Some(catch_up_id) = catch_up_id {
        return Placement::Hold {
            reason: AlertReason::CatchUp,
            catch_up_id: Some(catch_up_id.to_string()),
            due_at: catch_up_due(now, context.open_batch_since),
        };
    }
    if in_quiet_hours(now) {
        return Placement::Hold {
            reason: AlertReason::Night,
            catch_up_id: None,
            due_at: next_morning(now),
        };
    }
    if context.immediate_in_window >= CEILING {
        return Placement::Hold {
            reason: AlertReason::Ceiling,
            catch_up_id: None,
            due_at: next_hour(now),
        };
    }
    Placement::Send
}

pub fn valid_catch_up_id(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn open() -> AlertContext {
        AlertContext {
            immediate_in_window: 0,
            open_batch_since: None,
        }
    }

    #[test]
    fn quiet_hours_run_from_22_to_06_in_brasilia_time() {
        assert!(in_quiet_hours(at("2026-10-30T22:00:00-03:00")));
        assert!(in_quiet_hours(at("2026-10-30T02:30:00-03:00")));
        assert!(!in_quiet_hours(at("2026-10-30T06:00:00-03:00")));
        assert!(!in_quiet_hours(at("2026-10-30T21:59:59-03:00")));
        assert!(in_quiet_hours(at("2026-10-31T01:00:00Z")));
    }

    #[test]
    fn the_next_morning_is_the_coming_06_00_in_brasilia_time() {
        assert_eq!(
            next_morning(at("2026-10-30T23:10:00-03:00")),
            at("2026-10-31T06:00:00-03:00")
        );
        assert_eq!(
            next_morning(at("2026-10-31T03:10:00-03:00")),
            at("2026-10-31T06:00:00-03:00")
        );
        assert_eq!(
            next_morning(at("2026-10-31T06:00:00-03:00")),
            at("2026-11-01T06:00:00-03:00")
        );
        assert!(is_morning(at("2026-10-31T06:00:00-03:00")));
        assert!(!is_morning(at("2026-10-31T06:00:01-03:00")));
    }

    #[test]
    fn the_next_hour_is_the_start_of_the_following_hour() {
        assert_eq!(
            next_hour(at("2026-10-30T10:59:59.5Z")),
            at("2026-10-30T11:00:00Z")
        );
        assert_eq!(
            next_hour(at("2026-10-30T11:00:00Z")),
            at("2026-10-30T12:00:00Z")
        );
    }

    #[test]
    fn a_day_arrival_goes_at_once() {
        assert_eq!(
            place(at("2026-10-30T10:00:00-03:00"), None, open()),
            Placement::Send
        );
    }

    #[test]
    fn a_night_arrival_is_held_until_the_morning() {
        assert_eq!(
            place(at("2026-10-30T23:00:00-03:00"), None, open()),
            Placement::Hold {
                reason: AlertReason::Night,
                catch_up_id: None,
                due_at: at("2026-10-31T06:00:00-03:00"),
            }
        );
    }

    #[test]
    fn the_twenty_first_arrival_of_the_hour_is_held_to_the_next_hour() {
        let full = AlertContext {
            immediate_in_window: 20,
            ..open()
        };
        let almost = AlertContext {
            immediate_in_window: 19,
            ..open()
        };

        assert_eq!(
            place(at("2026-10-30T10:15:00-03:00"), None, almost),
            Placement::Send
        );
        assert_eq!(
            place(at("2026-10-30T10:15:00-03:00"), None, full),
            Placement::Hold {
                reason: AlertReason::Ceiling,
                catch_up_id: None,
                due_at: at("2026-10-30T11:00:00-03:00"),
            }
        );
    }

    #[test]
    fn a_catch_up_arrival_is_held_even_at_night_or_over_the_ceiling() {
        let full = AlertContext {
            immediate_in_window: 20,
            ..open()
        };

        for now in ["2026-10-30T10:00:00-03:00", "2026-10-30T23:00:00-03:00"] {
            assert_eq!(
                place(at(now), Some("ep-1"), full),
                Placement::Hold {
                    reason: AlertReason::CatchUp,
                    catch_up_id: Some("ep-1".to_string()),
                    due_at: at(now) + Duration::minutes(10),
                }
            );
        }
    }

    #[test]
    fn a_catch_up_batch_waits_ten_minutes_after_its_latest_row_but_never_past_two_hours() {
        let first = at("2026-10-30T10:00:00-03:00");

        assert_eq!(
            catch_up_due(first + Duration::minutes(30), Some(first)),
            first + Duration::minutes(40)
        );
        assert_eq!(
            catch_up_due(first + Duration::minutes(115), Some(first)),
            first + Duration::minutes(120)
        );
    }

    #[test]
    fn a_catch_up_id_is_one_to_sixty_four_letters_digits_or_hyphens() {
        assert!(valid_catch_up_id("0192f4a8-7c1d-7b52-a3e0-5f1d2c9b8a47"));
        assert!(valid_catch_up_id(&"a".repeat(64)));
        assert!(!valid_catch_up_id(""));
        assert!(!valid_catch_up_id(&"a".repeat(65)));
        assert!(!valid_catch_up_id("a b"));
        assert!(!valid_catch_up_id("a_b"));
        assert!(!valid_catch_up_id("é"));
    }

    #[test]
    fn every_stored_text_round_trips() {
        for reason in AlertReason::ALL {
            assert_eq!(reason.as_str().parse::<AlertReason>().unwrap(), *reason);
        }
        for status in AlertStatus::ALL {
            assert_eq!(status.as_str().parse::<AlertStatus>().unwrap(), *status);
        }
        for mode in AwaitingAlertMode::ALL {
            assert_eq!(mode.as_str().parse::<AwaitingAlertMode>().unwrap(), *mode);
        }
    }
}
