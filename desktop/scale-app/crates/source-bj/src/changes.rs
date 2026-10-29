//! The BJ change feed (ADR 0006, Decision 16): `dbo.TicketsLog` read as `(Id, Operacao, DataAlteracao)`.
//! Everything here is pure; the query and the row decoding are in `queries.rs` and `db.rs`.

use chrono::{DateTime, Duration, FixedOffset, NaiveDateTime, TimeZone};
use chrono_tz::Tz;
use scale_core::{ChangeKind, ChangeMark, ChangePage, SourceCursor};

use crate::schema::{LOG_OP_DELETED, LOG_OP_UPDATED, LOG_OVERLAP_MINUTES};

const TOKEN_TIME: &str = "%Y-%m-%dT%H:%M:%S%.9f";
const TOKEN_TIME_PARSE: &str = "%Y-%m-%dT%H:%M:%S%.f";
/// An unknown `Operacao` is shown in the diagnostics; keep only the start of a surprising value.
const OTHER_MAX_CHARS: usize = 64;

/// A position in the log: the keyset `(DataAlteracao, Id)`, raw local value, no zone.
pub type Position = (NaiveDateTime, i64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRow {
    /// `None`: the id is NULL or unreadable; the row is skipped, it never becomes a mark.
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
        other => ChangeKind::Other(
            other
                .unwrap_or_default()
                .chars()
                .take(OTHER_MAX_CHARS)
                .collect(),
        ),
    }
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
pub fn start(cursor: Option<&SourceCursor>, since_local: NaiveDateTime) -> Start {
    let fresh = Start {
        from: lowest(since_local),
        high: lowest(since_local),
    };
    let Some(token) = cursor.map(SourceCursor::as_str) else {
        return fresh;
    };
    let parts: Vec<&str> = token.split('|').collect();
    match parts.as_slice() {
        ["r", t, id] => match parse_position(t, id) {
            Some(high) => Start {
                from: lowest((high.0 - Duration::minutes(LOG_OVERLAP_MINUTES)).max(since_local)),
                high,
            },
            None => fresh,
        },
        ["c", t, id, ht, hid] => match (parse_position(t, id), parse_position(ht, hid)) {
            (Some(from), Some(high)) => Start { from, high },
            _ => fresh,
        },
        // An unreadable cursor starts at the setup date: more rows read, never fewer.
        _ => fresh,
    }
}

fn local_to_offset(zone: Tz, at: NaiveDateTime) -> DateTime<FixedOffset> {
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

/// Builds the page from up to `limit + 1` rows in `(DataAlteracao, Id)` order.
pub fn page(rows: &[LogRow], limit: usize, start: &Start, zone: Tz) -> ChangePage {
    let more = rows.len() > limit;
    let mut keep = rows.len().min(limit);
    // A page never ends inside a run of rows with the same key: the keyset would lose the rest of the run.
    // (A run as long as the whole page is kept as it is.)
    if more {
        let key = |row: &LogRow| (row.at, row.id.unwrap_or(i64::MIN));
        while keep > 1 && key(&rows[keep - 1]) == key(&rows[keep]) {
            keep -= 1;
        }
    }
    let kept = &rows[..keep];
    let marks = kept
        .iter()
        .filter_map(|row| {
            Some(ChangeMark {
                external_id: row.id?.to_string(),
                kind: kind_of(row.operation.as_deref()),
                at: local_to_offset(zone, row.at),
            })
        })
        .collect();
    let last = kept.last().map(|row| (row.at, row.id.unwrap_or(i64::MIN)));
    let token = if more {
        let at = last.unwrap_or(start.from);
        format!("c|{}|{}", time(at), time(start.high))
    } else {
        let high = last.map_or(start.high, |last| last.max(start.high));
        format!("r|{}", time(high))
    };
    ChangePage {
        marks,
        next: SourceCursor::new(token),
        more,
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
            "ATUALIZAÇÃO\t",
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
        let first = start(None, since);
        assert_eq!(first.from, (since, i64::MIN));
        let resting = SourceCursor::new(format!("r|{}", time((at("2026-10-29 10:00:00.003"), 7))));
        let s = start(Some(&resting), since);
        assert_eq!(s.from, (at("2026-10-29 09:50:00.003"), i64::MIN));
        assert_eq!(s.high, (at("2026-10-29 10:00:00.003"), 7));
        // the overlap never goes before the setup date
        let early = SourceCursor::new(format!("r|{}", time((at("2026-10-01 00:05:00"), 7))));
        assert_eq!(start(Some(&early), since).from, (since, i64::MIN));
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
            let s = start(Some(&SourceCursor::new(bad)), since);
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
        let p = page(&rows, 200, &start(None, since), Sao_Paulo);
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
        let s = start(Some(&resting), since);
        let rows = vec![row(5, LOG_OP_UPDATED, "2026-10-29 09:55:00")];
        let p = page(&rows, 200, &s, Sao_Paulo);
        assert_eq!(p.next, resting);
        let empty = page(&[], 200, &s, Sao_Paulo);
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
            let s = start(cursor.as_ref(), since);
            let fetched: Vec<LogRow> = all
                .iter()
                .filter(|r| (r.at, r.id.unwrap()) > s.from)
                .take(3)
                .cloned()
                .collect();
            let p = page(&fetched, 2, &s, Sao_Paulo);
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
        let p = page(&rows, 200, &start(None, since), Sao_Paulo);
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
}
