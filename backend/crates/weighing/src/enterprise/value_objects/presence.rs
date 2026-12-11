use chrono::{DateTime, Datelike, Duration, Utc};
use shared_kernel::DomainError;

use crate::enterprise::value_objects::scale_review::{PresenceSource, RemovalOrigin};
use crate::enterprise::value_objects::weights::moment;

pub const TOLERANCE: Duration = Duration::minutes(5);

const SENTINEL_YEARS: [i32; 2] = [1, 9999];

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn parse(field: &'static str, text: &str, message: &str) -> Result<DateTime<Utc>, DomainError> {
    let parsed = DateTime::parse_from_rfc3339(text.trim()).map_err(|_| invalid(field, message))?;
    let utc = parsed.with_timezone(&Utc);
    if SENTINEL_YEARS.contains(&parsed.year()) || SENTINEL_YEARS.contains(&utc.year()) {
        return Err(invalid(field, message));
    }
    Ok(utc)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceReport {
    present: bool,
    observed_at: DateTime<Utc>,
    removed_at_scale_at: Option<DateTime<Utc>>,
    backlog: bool,
    source: Option<PresenceSource>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettledReport {
    present: bool,
    observed_at: DateTime<Utc>,
    removed_at_scale_at: Option<DateTime<Utc>>,
    backlog: bool,
    source: Option<PresenceSource>,
}

impl PresenceReport {
    pub fn new(
        present: Option<bool>,
        observed_at: Option<&str>,
        removed_at_scale_at: Option<&str>,
        backlog: bool,
    ) -> Result<Self, DomainError> {
        let present =
            present.ok_or_else(|| invalid("present", "Informe se o ticket está na balança."))?;
        let observed_at = parse(
            "observed_at",
            observed_at
                .ok_or_else(|| invalid("observed_at", "Informe quando a balança foi vista."))?,
            "A data e a hora da observação são inválidas. Use o formato ISO 8601 com o fuso.",
        )?;
        let removed_at_scale_at = match removed_at_scale_at {
            None => None,
            Some(_) if present => {
                return Err(invalid(
                    "removed_at_scale_at",
                    "A exclusão na balança só vale com present falso.",
                ));
            }
            Some(text) => Some(parse(
                "removed_at_scale_at",
                text,
                "A data e a hora da exclusão na balança são inválidas. Use o formato ISO 8601 com o fuso.",
            )?),
        };
        Ok(Self {
            present,
            observed_at,
            removed_at_scale_at,
            backlog,
            source: None,
        })
    }

    pub fn with_source(self, source: Option<&str>) -> Result<Self, DomainError> {
        Ok(Self {
            source: source.map(str::parse).transpose()?,
            ..self
        })
    }

    pub fn settle(&self, now: DateTime<Utc>) -> Result<SettledReport, DomainError> {
        if self.observed_at > now + TOLERANCE {
            return Err(DomainError::Rule {
                code: "clock_skew",
                message: "O relógio do computador da balança está adiantado. Acerte a data e a hora do Windows."
                    .to_string(),
            });
        }
        if let Some(removed_at) = self.removed_at_scale_at
            && (removed_at > self.observed_at + TOLERANCE || removed_at > now + TOLERANCE)
        {
            return Err(invalid(
                "removed_at_scale_at",
                "A data da exclusão na balança está no futuro.",
            ));
        }
        Ok(SettledReport {
            present: self.present,
            observed_at: moment(self.observed_at.min(now)),
            removed_at_scale_at: self.removed_at_scale_at.map(moment),
            backlog: self.backlog,
            source: self.source,
        })
    }
}

impl SettledReport {
    pub fn present(&self) -> bool {
        self.present
    }

    pub fn observed_at(&self) -> DateTime<Utc> {
        self.observed_at
    }

    pub fn removed_at_scale_at(&self) -> Option<DateTime<Utc>> {
        self.removed_at_scale_at
    }

    pub fn backlog(&self) -> bool {
        self.backlog
    }

    pub fn origin(&self) -> RemovalOrigin {
        PresenceSource::origin(self.source)
    }

    pub fn clamped(&self, raw: &PresenceReport) -> bool {
        self.observed_at < moment(raw.observed_at)
    }

    pub fn check_floor(&self, ticket_created_at: DateTime<Utc>) -> Result<(), DomainError> {
        let floor = ticket_created_at - TOLERANCE;
        if self.observed_at < floor {
            return Err(invalid(
                "observed_at",
                "A data da observação é anterior à chegada do ticket ao sistema. Acerte a data e a hora do Windows.",
            ));
        }
        if self
            .removed_at_scale_at
            .is_some_and(|removed_at| removed_at < floor)
        {
            return Err(invalid(
                "removed_at_scale_at",
                "A data da exclusão na balança é anterior à chegada do ticket ao sistema.",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn report(
        present: bool,
        observed: &str,
        removed: Option<&str>,
    ) -> Result<PresenceReport, DomainError> {
        PresenceReport::new(Some(present), Some(observed), removed, false)
    }

    fn field(result: Result<impl std::fmt::Debug, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected an invalid field, got {other:?}"),
        }
    }

    #[test]
    fn a_time_needs_an_offset_and_is_never_a_default_or_sentinel_year() {
        for observed in [
            "2026-10-29T14:20:05",
            "2026-10-29",
            "yesterday",
            "",
            "0001-01-01T00:00:00Z",
            "9999-12-31T23:59:59Z",
            "0001-01-01T00:00:00+03:00",
            "9999-12-31T23:59:59-03:00",
        ] {
            assert_eq!(
                field(report(false, observed, None)),
                "observed_at",
                "{observed}"
            );
        }
        assert_eq!(
            field(PresenceReport::new(Some(false), None, None, false)),
            "observed_at"
        );
        assert_eq!(
            field(PresenceReport::new(
                None,
                Some("2026-10-29T14:20:05Z"),
                None,
                false
            )),
            "present"
        );
    }

    #[test]
    fn the_source_sets_the_origin_and_an_unknown_one_is_invalid() {
        let now = at("2026-10-29T18:00:00Z");
        let settle = |source| {
            report(false, "2026-10-29T17:00:00Z", None)
                .unwrap()
                .with_source(source)
                .map(|report| report.settle(now).unwrap().origin())
        };

        assert_eq!(settle(None).unwrap(), RemovalOrigin::AppReport);
        assert_eq!(settle(Some("log")).unwrap(), RemovalOrigin::AppReport);
        assert_eq!(
            settle(Some("reconciliation")).unwrap(),
            RemovalOrigin::Reconciliation
        );
        assert_eq!(field(settle(Some("manual"))), "source");
    }

    #[test]
    fn the_backlog_mark_is_kept_through_settling() {
        let settled = PresenceReport::new(Some(false), Some("2026-10-29T17:00:00Z"), None, true)
            .unwrap()
            .settle(at("2026-10-29T18:00:00Z"))
            .unwrap();

        assert!(settled.backlog());
    }

    #[test]
    fn the_offset_is_converted_to_utc() {
        let settled = report(false, "2026-10-29T14:20:05-03:00", None)
            .unwrap()
            .settle(at("2026-10-29T18:00:00Z"))
            .unwrap();

        assert_eq!(settled.observed_at(), at("2026-10-29T17:20:05Z"));
    }

    #[test]
    fn the_scale_delete_time_only_comes_with_an_absent_ticket_and_is_checked() {
        let now = at("2026-10-29T18:00:00Z");

        assert_eq!(
            field(report(
                true,
                "2026-10-29T17:00:00Z",
                Some("2026-10-29T16:59:00Z")
            )),
            "removed_at_scale_at"
        );
        for removed in [
            "0001-01-01T00:00:00Z",
            "9999-12-31T23:59:59Z",
            "2026-10-29T16:59:00",
        ] {
            assert_eq!(
                field(report(false, "2026-10-29T17:00:00Z", Some(removed))),
                "removed_at_scale_at",
                "{removed}"
            );
        }
        assert_eq!(
            field(
                report(false, "2026-10-29T17:00:00Z", Some("2026-10-29T17:05:01Z"))
                    .unwrap()
                    .settle(now)
            ),
            "removed_at_scale_at"
        );
        assert!(
            report(false, "2026-10-29T17:00:00Z", Some("2026-10-29T17:05:00Z"))
                .unwrap()
                .settle(now)
                .is_ok()
        );
    }

    #[test]
    fn the_scale_delete_time_cannot_pass_the_server_clock_by_more_than_five_minutes() {
        let now = at("2026-10-29T17:00:00Z");
        let report = report(false, "2026-10-29T17:04:00Z", Some("2026-10-29T17:06:00Z")).unwrap();

        assert_eq!(field(report.settle(now)), "removed_at_scale_at");
    }

    #[test]
    fn an_observation_up_to_five_minutes_ahead_is_clamped_to_the_server_clock() {
        let now = at("2026-10-29T17:00:00.123456789Z");
        let raw = report(false, "2026-10-29T17:05:00Z", None).unwrap();

        let settled = raw.settle(now).unwrap();

        assert_eq!(settled.observed_at(), at("2026-10-29T17:00:00.123456Z"));
        assert!(settled.clamped(&raw));
    }

    #[test]
    fn an_observation_more_than_five_minutes_ahead_is_clock_skew() {
        let now = at("2026-10-29T17:00:00Z");

        assert!(matches!(
            report(false, "2026-10-29T17:05:01Z", None)
                .unwrap()
                .settle(now),
            Err(DomainError::Rule {
                code: "clock_skew",
                ..
            })
        ));
    }

    #[test]
    fn the_times_are_cut_to_microseconds() {
        let settled = report(
            false,
            "2026-10-29T16:00:00.123456789Z",
            Some("2026-10-29T15:59:00.987654321Z"),
        )
        .unwrap()
        .settle(at("2026-10-29T17:00:00Z"))
        .unwrap();

        assert_eq!(settled.observed_at(), at("2026-10-29T16:00:00.123456Z"));
        assert_eq!(
            settled.removed_at_scale_at(),
            Some(at("2026-10-29T15:59:00.987654Z"))
        );
    }

    #[test]
    fn nothing_is_seen_missing_before_the_ticket_existed_minus_five_minutes() {
        let created_at = at("2026-10-29T17:00:00Z");
        let settle = |observed: &str, removed: Option<&str>| {
            report(false, observed, removed)
                .unwrap()
                .settle(at("2026-10-29T18:00:00Z"))
                .unwrap()
        };

        assert!(
            settle("2026-10-29T16:55:00Z", None)
                .check_floor(created_at)
                .is_ok()
        );
        assert_eq!(
            field(settle("2026-10-29T16:54:59Z", None).check_floor(created_at)),
            "observed_at"
        );
        assert_eq!(
            field(
                settle("2026-10-29T17:30:00Z", Some("2026-10-29T16:54:59Z"))
                    .check_floor(created_at)
            ),
            "removed_at_scale_at"
        );
    }
}
