//! The BJ change feed (ADR 0006, Decision 16): `dbo.TicketsLog` read as `(Id, Operacao, DataAlteracao)`.
//! Everything here is pure; the query and the row decoding are in `queries.rs` and `db.rs`.

use chrono::{DateTime, Duration, FixedOffset, NaiveDateTime, TimeZone, Timelike};
use chrono_tz::Tz;
use scale_core::{ChangeKind, ChangeMark, ChangePage, SourceCursor};

use crate::schema::{LOG_OP_DELETED, LOG_OP_UPDATED, LOG_OVERLAP_MINUTES, LOG_SERIES_CAP};

const TOKEN_TIME: &str = "%Y-%m-%dT%H:%M:%S%.9f";
const TOKEN_TIME_PARSE: &str = "%Y-%m-%dT%H:%M:%S%.f";
/// An unknown `Operacao` is shown in the diagnostics; keep only the start of a surprising value.
const OTHER_MAX_CHARS: usize = 64;
/// A log row dated later than the PC's clock plus this is a clock fault: it counts as "future" and never moves the cursor.
pub const FUTURE_SLACK_MINUTES: i64 = 5;

/// A position in the log: the keyset `(DataAlteracao, Id)`, raw local value, no zone.
pub type Position = (NaiveDateTime, i64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRow {
    /// `None`: the id is NULL; the row is skipped, it never becomes a mark.
    pub id: Option<i64>,
    pub operation: Option<String>,
    pub at: NaiveDateTime,
}

/// Where a call starts and the highest position the cursor has already reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub from: Position,
    pub high: Position,
}

pub fn kind_of(operation: Option<&str>) -> ChangeKind {
    match operation {
        Some(LOG_OP_UPDATED) => ChangeKind::Updated,
        Some(LOG_OP_DELETED) => ChangeKind::Deleted,
        other => ChangeKind::Other(untrusted_text(other.unwrap_or_default())),
    }
}

/// An unknown `Operacao` is untrusted text that reaches logs and the diagnostics screen: control
/// characters, line breaks and bidirectional controls become U+FFFD, then it is cut.
fn untrusted_text(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            let unsafe_char = c.is_control()
                || matches!(
                    c,
                    '\u{2028}' | '\u{2029}' | '\u{200E}' | '\u{200F}' | '\u{061C}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}'
                );
            if unsafe_char { '\u{FFFD}' } else { c }
        })
        .take(OTHER_MAX_CHARS)
        .collect()
}

fn lowest(at: NaiveDateTime) -> Position {
    (at, i64::MIN)
}

fn time(position: Position) -> String {
    format!("{}|{}", position.0.format(TOKEN_TIME), position.1)
}

fn parse_position(time: &str, id: &str) -> Option<Position> {
    Some((
        NaiveDateTime::parse_from_str(time, TOKEN_TIME_PARSE).ok()?,
        id.parse().ok()?,
    ))
}

/// `r|<time>|<id>`: the call finished, `<time>|<id>` is the highest position read (the next call starts
/// `LOG_OVERLAP_MINUTES` before it). `c|<time>|<id>|<time>|<id>`: the call has more pages, the first
/// position is where the next page starts, the second the highest position of the cursor before the call.
/// The highest time the cursor may rest at: the PC's clock plus `FUTURE_SLACK_MINUTES`.
pub fn future_cap(now_local: NaiveDateTime) -> NaiveDateTime {
    now_local + Duration::minutes(FUTURE_SLACK_MINUTES)
}

pub fn start(
    cursor: Option<&SourceCursor>,
    since_local: NaiveDateTime,
    now_local: NaiveDateTime,
) -> Start {
    let fresh = Start {
        from: lowest(since_local),
        high: lowest(since_local),
    };
    let Some(token) = cursor.map(SourceCursor::as_str) else {
        return fresh;
    };
    let parts: Vec<&str> = token.split('|').collect();
    match parts.as_slice() {
        ["r", t, id] => match parse_position(t, id).map(|p| clamp(p, now_local)) {
            Some(high) => Start {
                from: lowest((high.0 - Duration::minutes(LOG_OVERLAP_MINUTES)).max(since_local)),
                high,
            },
            None => fresh,
        },
        ["c", t, id, ht, hid] => match (parse_position(t, id), parse_position(ht, hid)) {
            (Some(from), Some(high)) => Start {
                from,
                high: clamp(high, now_local),
            },
            _ => fresh,
        },
        // An unreadable cursor starts at the setup date: more rows read, never fewer.
        _ => fresh,
    }
}

fn clamp(position: Position, now_local: NaiveDateTime) -> Position {
    position.min((future_cap(now_local), i64::MAX))
}

/// The mark's time is the one SQL Server shows: `datetime` ticks of 1/300 s (3.333 ms) come out of the
/// driver exact (`.003333333`), and become milliseconds (`.003`, `.007`). The cursor keeps the exact
/// tick, so `CAST(@p AS datetime)` returns to the same tick; the mark's time is a function of the tick,
/// so `(external_id, kind, at)` is the same in every cycle that re-reads the row.
fn millis(at: NaiveDateTime) -> NaiveDateTime {
    let ms = (i64::from(at.nanosecond()) + 500_000) / 1_000_000;
    at.with_nanosecond(0).unwrap_or(at) + Duration::milliseconds(ms)
}

fn local_to_offset(zone: Tz, at: NaiveDateTime) -> DateTime<FixedOffset> {
    let at = millis(at);
    zone.from_local_datetime(&at)
        .earliest()
        // a time inside a spring-forward gap does not exist: take the same minute after the gap
        .or_else(|| {
            zone.from_local_datetime(&(at + Duration::hours(1)))
                .earliest()
        })
        .unwrap_or_else(|| zone.from_utc_datetime(&at))
        .fixed_offset()
}

/// The key a series of equal rows shares.
fn key(row: &LogRow) -> Position {
    (row.at, row.id.unwrap_or(i64::MIN))
}

/// `Some(key)` when the page of `limit + 1` rows is one series of rows with the same `(DataAlteracao, Id)`:
/// cutting it would lose the rest of the series, so the caller reads the whole series with
/// `queries::log_series` and builds the page with `series_page`.
pub fn whole_page_series(rows: &[LogRow], limit: usize) -> Option<Position> {
    (rows.len() > limit && key(&rows[0]) == key(&rows[limit])).then(|| key(&rows[0]))
}

fn marks_of(rows: &[LogRow], zone: Tz) -> Vec<ChangeMark> {
    rows.iter()
        .filter_map(|row| {
            Some(ChangeMark {
                external_id: row.id?.to_string(),
                kind: kind_of(row.operation.as_deref()),
                at: local_to_offset(zone, row.at),
            })
        })
        .collect()
}

fn rest(last: Option<Position>, start: &Start, now_local: NaiveDateTime) -> String {
    let high = last.map_or(start.high, |last| last.max(start.high));
    format!("r|{}", time(clamp(high, now_local)))
}

/// Distinct future-dated rows of the delivered page: rows that are the same mark (id, operation, time)
/// count once. The core shows the value of the last cycle, it does not add the cycles up.
fn count(rows: &[LogRow], now_local: NaiveDateTime) -> u32 {
    let cap = future_cap(now_local);
    let distinct: std::collections::HashSet<_> = rows
        .iter()
        .filter(|row| row.at > cap)
        .map(|row| (row.id, row.operation.as_deref(), row.at))
        .collect();
    u32::try_from(distinct.len()).unwrap_or(u32::MAX)
}

/// Delete rows whose `Id` is NULL: no ticket can be named, so they make no mark (the absence path finds the
/// ticket later). Counted only for a warning in the log, without data.
pub fn deletes_without_id(rows: &[LogRow]) -> usize {
    rows.iter()
        .filter(|row| row.id.is_none() && row.operation.as_deref() == Some(LOG_OP_DELETED))
        .count()
}

/// A series read with `LOG_SERIES_CAP + 1` rows that holds more than the cap was cut by the query: the rows
/// beyond it (a delete sorts after an update) would be lost, so the caller fails the call instead.
pub fn series_fits(series: &[LogRow]) -> bool {
    i64::try_from(series.len()).is_ok_and(|len| len <= LOG_SERIES_CAP)
}

/// The whole series of `at` (one key); more rows may follow it.
pub fn series_page(
    series: &[LogRow],
    at: Position,
    start: &Start,
    zone: Tz,
    now_local: NaiveDateTime,
) -> ChangePage {
    ChangePage {
        future_rows: count(series, now_local),
        marks: marks_of(series, zone),
        next: SourceCursor::new(format!("c|{}|{}", time(at), time(start.high))),
        more: true,
    }
}

/// Builds the page from up to `limit + 1` rows in `(DataAlteracao, Id)` order (`limit >= 2`, and the page is
/// not a whole series, see `whole_page_series`). A page never ends inside a run of rows with the same key:
/// the run goes to the next call, because the keyset resumes after the key.
pub fn page(
    rows: &[LogRow],
    limit: usize,
    start: &Start,
    zone: Tz,
    now_local: NaiveDateTime,
) -> ChangePage {
    let more = rows.len() > limit;
    let mut keep = rows.len().min(limit);
    if more {
        while keep > 1 && key(&rows[keep - 1]) == key(&rows[keep]) {
            keep -= 1;
        }
    }
    let kept = &rows[..keep];
    let last = kept.last().map(key);
    let next = if more {
        format!(
            "c|{}|{}",
            time(last.unwrap_or(start.from)),
            time(start.high)
        )
    } else {
        rest(last, start, now_local)
    };
    ChangePage {
        marks: marks_of(kept, zone),
        next: SourceCursor::new(next),
        more,
        future_rows: count(kept, now_local),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::America::Sao_Paulo;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f").unwrap()
    }

    fn row(id: i64, op: &str, t: &str) -> LogRow {
        LogRow {
            id: Some(id),
            operation: Some(op.to_owned()),
            at: at(t),
        }
    }

    fn now() -> NaiveDateTime {
        at("2026-10-30 00:00:00")
    }

    #[test]
    fn a_series_longer_than_the_cap_does_not_fit() {
        let rows = |n: i64| -> Vec<LogRow> {
            (0..n)
                .map(|_| row(7, "EXCLUS\u{C3}O", "2026-10-17 12:00:00"))
                .collect()
        };
        assert!(series_fits(&rows(LOG_SERIES_CAP)));
        assert!(!series_fits(&rows(LOG_SERIES_CAP + 1)));
        assert!(series_fits(&[]));
    }

    #[test]
    fn deletes_without_an_id_are_counted_and_make_no_mark() {
        let mut rows = vec![
            row(7, "EXCLUS\u{C3}O", "2026-10-17 12:00:00"),
            row(8, "ATUALIZA\u{C7}\u{C3}O", "2026-10-17 12:00:00"),
        ];
        rows.push(LogRow {
            id: None,
            ..row(0, "EXCLUS\u{C3}O", "2026-10-17 12:01:00")
        });
        rows.push(LogRow {
            id: None,
            ..row(0, "ATUALIZA\u{C7}\u{C3}O", "2026-10-17 12:01:00")
        });
        assert_eq!(deletes_without_id(&rows), 1);
        assert_eq!(marks_of(&rows, chrono_tz::America::Sao_Paulo).len(), 2);
    }

    fn utf16le(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn the_constants_are_the_bytes_of_the_guide() {
        assert_eq!(
            utf16le(LOG_OP_UPDATED),
            [
                0x41, 0x00, 0x54, 0x00, 0x55, 0x00, 0x41, 0x00, 0x4C, 0x00, 0x49, 0x00, 0x5A, 0x00,
                0x41, 0x00, 0xC7, 0x00, 0xC3, 0x00, 0x4F, 0x00
            ]
        );
        assert_eq!(
            utf16le(LOG_OP_DELETED),
            [
                0x45, 0x00, 0x58, 0x00, 0x43, 0x00, 0x4C, 0x00, 0x55, 0x00, 0x53, 0x00, 0xC3, 0x00,
                0x4F, 0x00
            ]
        );
        assert_eq!(
            (
                LOG_OP_UPDATED.chars().count(),
                LOG_OP_DELETED.chars().count()
            ),
            (11, 8)
        );
    }

    #[test]
    fn operation_is_mapped_by_exact_equality() {
        assert_eq!(kind_of(Some(LOG_OP_UPDATED)), ChangeKind::Updated);
        assert_eq!(kind_of(Some(LOG_OP_DELETED)), ChangeKind::Deleted);
        for other in [
            "EXCLUSÃO ",
            " EXCLUSÃO",
            "exclusão",
            "EXCLUSAO",
            "EXCLUS\u{41}\u{303}O",
            "ATUALIZAÇÃO ",
            "INSERÇÃO",
            "",
        ] {
            assert_eq!(
                kind_of(Some(other)),
                ChangeKind::Other(other.to_owned()),
                "{other:?}"
            );
        }
        assert_eq!(kind_of(None), ChangeKind::Other(String::new()));
        let long = "x".repeat(500);
        assert_eq!(kind_of(Some(&long)), ChangeKind::Other("x".repeat(64)));
    }

    #[test]
    fn a_first_call_starts_at_the_setup_date_and_a_resting_cursor_overlaps_ten_minutes() {
        let since = at("2026-10-01 00:00:00");
        let first = start(None, since, now());
        assert_eq!(first.from, (since, i64::MIN));
        let resting = SourceCursor::new(format!("r|{}", time((at("2026-10-29 10:00:00.003"), 7))));
        let s = start(Some(&resting), since, now());
        assert_eq!(s.from, (at("2026-10-29 09:50:00.003"), i64::MIN));
        assert_eq!(s.high, (at("2026-10-29 10:00:00.003"), 7));
        // the overlap never goes before the setup date
        let early = SourceCursor::new(format!("r|{}", time((at("2026-10-01 00:05:00"), 7))));
        assert_eq!(start(Some(&early), since, now()).from, (since, i64::MIN));
    }

    #[test]
    fn unreadable_cursors_start_at_the_setup_date() {
        let since = at("2026-10-01 00:00:00");
        for bad in [
            "",
            "garbage",
            "r|x|1",
            "r|2026-10-01T00:00:00.000000000|x",
            "c|1|2",
            "z|a|b",
        ] {
            let s = start(Some(&SourceCursor::new(bad)), since, now());
            assert_eq!(s.from, (since, i64::MIN), "{bad}");
        }
    }

    #[test]
    fn a_page_maps_marks_with_the_zone_and_rests_at_the_highest_position() {
        let since = at("2026-10-01 00:00:00");
        let rows = vec![
            row(5, LOG_OP_UPDATED, "2026-10-29 10:00:00.003"),
            row(6, LOG_OP_DELETED, "2026-10-29 10:01:00"),
            row(7, "???", "2026-10-29 10:02:00"),
        ];
        let p = page(&rows, 200, &start(None, since, now()), Sao_Paulo, now());
        assert!(!p.more);
        let kinds: Vec<_> = p
            .marks
            .iter()
            .map(|m| (m.external_id.as_str(), m.kind.clone()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("5", ChangeKind::Updated),
                ("6", ChangeKind::Deleted),
                ("7", ChangeKind::Other("???".to_owned()))
            ]
        );
        assert_eq!(
            p.marks[0].at.to_rfc3339(),
            "2026-10-29T10:00:00.003+00:00".replace("+00:00", "-03:00")
        );
        assert_eq!(
            p.next.as_str(),
            format!("r|{}", time((at("2026-10-29 10:02:00"), 7)))
        );
    }

    #[test]
    fn the_resting_cursor_never_goes_back_when_only_overlap_rows_come() {
        let since = at("2026-10-01 00:00:00");
        let resting = SourceCursor::new(format!("r|{}", time((at("2026-10-29 10:00:00"), 9))));
        let s = start(Some(&resting), since, now());
        let rows = vec![row(5, LOG_OP_UPDATED, "2026-10-29 09:55:00")];
        let p = page(&rows, 200, &s, Sao_Paulo, now());
        assert_eq!(p.next, resting);
        let empty = page(&[], 200, &s, Sao_Paulo, now());
        assert_eq!(empty.next, resting);
        assert!(empty.marks.is_empty() && !empty.more);
    }

    #[test]
    fn paging_goes_through_the_whole_log_and_a_run_of_one_time_is_not_split() {
        let since = at("2026-10-01 00:00:00");
        let t = "2026-10-29 10:00:00";
        let all = [
            row(1, LOG_OP_UPDATED, "2026-10-29 09:00:00"),
            row(2, LOG_OP_UPDATED, t),
            row(3, LOG_OP_UPDATED, t),
            row(3, LOG_OP_DELETED, t),
            row(4, LOG_OP_UPDATED, t),
            row(5, LOG_OP_UPDATED, "2026-10-29 11:00:00"),
        ];
        // simulate the SQL keyset over `all` with a page size of 2
        let mut cursor: Option<SourceCursor> = None;
        let mut seen = Vec::new();
        for _ in 0..10 {
            let s = start(cursor.as_ref(), since, now());
            let fetched: Vec<LogRow> = all
                .iter()
                .filter(|r| (r.at, r.id.unwrap()) > s.from)
                .take(3)
                .cloned()
                .collect();
            let p = page(&fetched, 2, &s, Sao_Paulo, now());
            seen.extend(
                p.marks
                    .iter()
                    .map(|m| (m.external_id.clone(), m.kind.clone())),
            );
            cursor = Some(p.next.clone());
            if !p.more {
                break;
            }
        }
        assert_eq!(seen.len(), 6, "{seen:?}");
        for (id, kind) in [
            ("1", ChangeKind::Updated),
            ("2", ChangeKind::Updated),
            ("3", ChangeKind::Updated),
            ("3", ChangeKind::Deleted),
            ("4", ChangeKind::Updated),
            ("5", ChangeKind::Updated),
        ] {
            assert!(
                seen.contains(&(id.to_owned(), kind.clone())),
                "{id} {kind:?}"
            );
        }
    }

    #[test]
    fn rows_without_a_readable_id_make_no_mark_and_do_not_stall_the_cursor() {
        let since = at("2026-10-01 00:00:00");
        let mut rows = vec![row(5, LOG_OP_UPDATED, "2026-10-29 10:00:00")];
        rows.push(LogRow {
            id: None,
            operation: Some(LOG_OP_DELETED.to_owned()),
            at: at("2026-10-29 10:01:00"),
        });
        let p = page(&rows, 200, &start(None, since, now()), Sao_Paulo, now());
        assert_eq!(p.marks.len(), 1);
        assert_eq!(
            p.next.as_str(),
            format!("r|{}", time((at("2026-10-29 10:01:00"), i64::MIN)))
        );
    }

    #[test]
    fn a_time_in_a_gap_of_the_zone_still_converts() {
        // America/Sao_Paulo has no daylight saving now; a zone that does must not make the feed fail
        let tz: Tz = "Europe/Lisbon".parse().unwrap();
        let mark = local_to_offset(tz, at("2026-03-29 01:30:00"));
        assert_eq!(mark.to_rfc3339(), "2026-03-29T02:30:00+01:00");
    }

    #[test]
    fn a_mark_time_is_the_millisecond_sql_server_shows_and_stays_the_same_between_cycles() {
        // datetime ticks come out of the driver as .003333333 and .006666667
        let tick1 = at("2026-10-14 08:35:00.003333333");
        let tick2 = at("2026-10-17 12:00:00.006666667");
        assert_eq!(
            local_to_offset(Sao_Paulo, tick1).to_rfc3339(),
            "2026-10-14T08:35:00.003-03:00"
        );
        assert_eq!(
            local_to_offset(Sao_Paulo, tick2).to_rfc3339(),
            "2026-10-17T12:00:00.007-03:00"
        );
        assert_eq!(
            local_to_offset(Sao_Paulo, at("2026-10-14 08:59:59.998333333")).to_rfc3339(),
            "2026-10-14T08:59:59.998-03:00"
        );
        assert_eq!(
            local_to_offset(Sao_Paulo, at("2026-10-14 08:59:59.999666667")).to_rfc3339(),
            "2026-10-14T09:00:00-03:00"
        );
        // the cursor keeps the exact tick
        let rows = vec![LogRow {
            id: Some(1),
            operation: None,
            at: tick1,
        }];
        let p = page(
            &rows,
            200,
            &start(None, at("2026-10-01 00:00:00"), now()),
            Sao_Paulo,
            now(),
        );
        assert_eq!(p.next.as_str(), format!("r|{}", time((tick1, 1))));
        assert!(p.next.as_str().contains(".003333333|1"));
        // and the same tick gives the same mark in a later cycle (overlap re-read)
        let again = page(
            &rows,
            200,
            &start(Some(&p.next), at("2026-10-01 00:00:00"), now()),
            Sao_Paulo,
            now(),
        );
        assert_eq!(p.marks, again.marks);
    }

    #[test]
    fn unknown_operation_text_is_untrusted_controls_and_bidi_become_the_replacement_character() {
        let nasty = "a\nb\0c\u{1B}[31md\u{202E}e\u{2028}f\u{2029}g\u{2066}h\u{2069}i\u{85}j\r\tk";
        let ChangeKind::Other(text) = kind_of(Some(nasty)) else {
            panic!()
        };
        assert_eq!(
            text,
            "a\u{FFFD}b\u{FFFD}c\u{FFFD}[31md\u{FFFD}e\u{FFFD}f\u{FFFD}g\u{FFFD}h\u{FFFD}i\u{FFFD}j\u{FFFD}\u{FFFD}k"
        );
        assert!(!text.chars().any(|c| c.is_control()));
        // normal accented text is kept
        assert_eq!(
            kind_of(Some("ALTERAÇÃO")),
            ChangeKind::Other("ALTERAÇÃO".to_owned())
        );
        // the known values are matched before any cleaning
        assert_eq!(kind_of(Some(LOG_OP_DELETED)), ChangeKind::Deleted);
    }

    #[test]
    fn the_cursor_never_rests_beyond_the_clock_plus_five_minutes() {
        let since = at("2026-10-01 00:00:00");
        let rows = vec![
            row(5, LOG_OP_UPDATED, "2026-10-29 10:00:00"),
            row(6, LOG_OP_DELETED, "2099-01-01 00:00:00"),
        ];
        assert_eq!(count(&rows, now()), 1);
        let p = page(&rows, 200, &start(None, since, now()), Sao_Paulo, now());
        assert_eq!(p.future_rows, 1);
        // both marks are still delivered; only the resting position is held back
        assert_eq!(p.marks.len(), 2);
        assert_eq!(
            p.next.as_str(),
            format!("r|{}", time((at("2026-10-30 00:05:00"), i64::MAX)))
        );
        // a cursor already in the future (written by a bad clock) is pulled back too
        let stored = SourceCursor::new(format!("r|{}", time((at("2099-01-01 00:00:00"), 6))));
        let s = start(Some(&stored), since, now());
        assert_eq!(s.high, (at("2026-10-30 00:05:00"), i64::MAX));
        assert_eq!(s.from, (at("2026-10-29 23:55:00"), i64::MIN));
        // a row 4 minutes ahead is a normal clock difference
        assert_eq!(
            count(&[row(1, LOG_OP_UPDATED, "2026-10-30 00:04:00")], now()),
            0
        );
        assert_eq!(page(&[], 200, &s, Sao_Paulo, now()).future_rows, 0);
        // a row cut to the next call is counted by the call that delivers it, not twice
        let future = |id| row(id, LOG_OP_UPDATED, "2099-01-01 00:00:00");
        let cut = [
            row(1, LOG_OP_UPDATED, "2026-10-29 09:00:00"),
            future(2),
            future(3),
        ];
        let first = page(&cut, 2, &start(None, since, now()), Sao_Paulo, now());
        assert!(first.more);
        assert_eq!((first.marks.len(), first.future_rows), (2, 1));
        // a series page counts its own rows
        let k = key(&future(7));
        let other = |id| LogRow {
            operation: Some(LOG_OP_DELETED.to_owned()),
            ..future(id)
        };
        let series = [future(7), other(7), future(7)];
        let sp = series_page(&series, k, &start(None, since, now()), Sao_Paulo, now());
        // three rows, two distinct marks
        assert_eq!((sp.marks.len(), sp.future_rows), (3, 2));
        // the same future row read in two cycles is one row each time, never a running total
        let rows = [future(9)];
        let a = page(&rows, 200, &start(None, since, now()), Sao_Paulo, now());
        let b = page(
            &rows,
            200,
            &start(Some(&a.next), since, now()),
            Sao_Paulo,
            now(),
        );
        assert_eq!((a.future_rows, b.future_rows), (1, 1));
    }

    /// The SQL keyset over `all` (already ordered), as `queries::log_page` and `queries::log_series` do it.
    fn run(all: &[LogRow], limit: usize) -> Vec<(String, ChangeKind)> {
        let since = at("2026-10-01 00:00:00");
        let mut cursor: Option<SourceCursor> = None;
        let mut seen = Vec::new();
        for _ in 0..50 {
            let s = start(cursor.as_ref(), since, now());
            let fetched: Vec<LogRow> = all
                .iter()
                .filter(|r| key(r) > s.from)
                .take(limit + 1)
                .cloned()
                .collect();
            let p = match whole_page_series(&fetched, limit) {
                Some(k) => {
                    let series: Vec<LogRow> = all.iter().filter(|r| key(r) == k).cloned().collect();
                    series_page(&series, k, &s, Sao_Paulo, now())
                }
                None => page(&fetched, limit, &s, Sao_Paulo, now()),
            };
            seen.extend(
                p.marks
                    .iter()
                    .map(|m| (m.external_id.clone(), m.kind.clone())),
            );
            cursor = Some(p.next.clone());
            if !p.more {
                break;
            }
        }
        seen
    }

    #[test]
    fn a_series_of_one_key_as_long_as_the_page_is_emitted_whole() {
        let t = "2026-10-29 10:00:00";
        let all = vec![
            row(1, LOG_OP_UPDATED, "2026-10-29 09:00:00"),
            row(12, LOG_OP_UPDATED, t),
            row(12, LOG_OP_DELETED, t),
            row(12, "x", t),
            row(13, LOG_OP_UPDATED, "2026-10-29 11:00:00"),
        ];
        for limit in [2, 3, 4, 200] {
            let seen = run(&all, limit);
            assert_eq!(seen.len(), 5, "limit {limit}: {seen:?}");
            for kind in [
                ChangeKind::Updated,
                ChangeKind::Deleted,
                ChangeKind::Other("x".to_owned()),
            ] {
                assert!(
                    seen.contains(&("12".to_owned(), kind.clone())),
                    "limit {limit} {kind:?}"
                );
            }
        }
        // the pair 12-U / 12-D alone, at the smallest page the adapter accepts
        let pair = &all[1..3];
        assert_eq!(run(pair, 2).len(), 2);
    }
}
