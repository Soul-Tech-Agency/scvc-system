use chrono::{DateTime, Duration, NaiveDate, Utc};
use uuid::Uuid;

use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::value_objects::calendar::{date_of, to_the_minute};

const WINDOW_HOURS: i64 = 24;
const LONG_MINUTES: i64 = 12 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PunchMark {
    pub at: DateTime<Utc>,
    pub punch_id: Uuid,
}

impl PunchMark {
    pub fn of(punch: &TimePunch) -> Self {
        Self {
            at: punch.punched_at(),
            punch_id: punch.id(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PunchRole {
    Entrada,
    Saida,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    entrada: PunchMark,
    saida: Option<PunchMark>,
    minutes: i64,
    long: bool,
    in_progress: bool,
    incomplete: bool,
}

fn within_window(entrada: PunchMark, next: PunchMark) -> bool {
    next.at - entrada.at <= Duration::hours(WINDOW_HOURS)
}

impl Pair {
    fn closed(entrada: PunchMark, saida: PunchMark) -> Self {
        let minutes = (to_the_minute(saida.at) - to_the_minute(entrada.at)).num_minutes();
        Self {
            entrada,
            saida: Some(saida),
            minutes,
            long: minutes > LONG_MINUTES,
            in_progress: false,
            incomplete: false,
        }
    }

    fn open(entrada: PunchMark, in_progress: bool) -> Self {
        Self {
            entrada,
            saida: None,
            minutes: 0,
            long: false,
            in_progress,
            incomplete: !in_progress,
        }
    }

    pub fn entrada(&self) -> PunchMark {
        self.entrada
    }

    pub fn saida(&self) -> Option<PunchMark> {
        self.saida
    }

    pub fn minutes(&self) -> i64 {
        self.minutes
    }

    pub fn long(&self) -> bool {
        self.long
    }

    pub fn in_progress(&self) -> bool {
        self.in_progress
    }

    pub fn incomplete(&self) -> bool {
        self.incomplete
    }

    pub fn day(&self) -> NaiveDate {
        date_of(self.entrada.at)
    }

    pub fn role_of(&self, punch_id: Uuid) -> Option<PunchRole> {
        if self.entrada.punch_id == punch_id {
            Some(PunchRole::Entrada)
        } else if self.saida.is_some_and(|saida| saida.punch_id == punch_id) {
            Some(PunchRole::Saida)
        } else {
            None
        }
    }
}

pub fn pairs<'a>(
    punches: impl IntoIterator<Item = &'a TimePunch>,
    now: DateTime<Utc>,
) -> Vec<Pair> {
    let mut marks: Vec<PunchMark> = punches
        .into_iter()
        .filter(|punch| !punch.disregarded())
        .map(PunchMark::of)
        .collect();
    marks.sort();

    let mut pairs = Vec::new();
    let mut open: Option<PunchMark> = None;
    for mark in marks {
        match open.take() {
            Some(entrada) if within_window(entrada, mark) => {
                pairs.push(Pair::closed(entrada, mark));
            }
            Some(entrada) => {
                pairs.push(Pair::open(entrada, false));
                open = Some(mark);
            }
            None => open = Some(mark),
        }
    }
    if let Some(entrada) = open {
        pairs.push(Pair::open(
            entrada,
            within_window(entrada, PunchMark { at: now, ..entrada }),
        ));
    }
    pairs
}

pub fn role_of(pairs: &[Pair], punch_id: Uuid) -> Option<PunchRole> {
    pairs.iter().find_map(|pair| pair.role_of(punch_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::time_punch::TimePunchRecord;
    use crate::enterprise::value_objects::punch_origin::PunchOrigin;

    fn brasilia(text: &str) -> DateTime<Utc> {
        format!("{text}-03:00").parse().unwrap()
    }

    fn punch(at: &str) -> TimePunch {
        TimePunch::restore(TimePunchRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::nil(),
            employee_id: Uuid::nil(),
            punched_at: brasilia(at),
            origin: PunchOrigin::Employee,
            disregarded: false,
            version: 1,
            created_at: brasilia(at),
        })
        .unwrap()
    }

    fn summary(pairs: &[Pair]) -> Vec<(String, Option<String>, i64, bool, bool)> {
        pairs
            .iter()
            .map(|pair| {
                (
                    pair.entrada().at.to_rfc3339(),
                    pair.saida().map(|saida| saida.at.to_rfc3339()),
                    pair.minutes(),
                    pair.long(),
                    pair.incomplete(),
                )
            })
            .collect()
    }

    fn at(text: &str) -> String {
        brasilia(text).to_rfc3339()
    }

    #[test]
    fn four_punches_are_two_pairs_of_eight_hours_and_four_minutes() {
        let punches = [
            punch("2026-10-16T07:58:00"),
            punch("2026-10-16T11:30:00"),
            punch("2026-10-16T13:00:00"),
            punch("2026-10-16T17:32:00"),
        ];

        let pairs = pairs(&punches, brasilia("2026-10-17T08:00:00"));

        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs.iter().map(Pair::minutes).sum::<i64>(), 8 * 60 + 4);
        assert_eq!(pairs[0].saida().unwrap().punch_id, punches[1].id());
        assert_eq!(role_of(&pairs, punches[2].id()), Some(PunchRole::Entrada));
        assert_eq!(role_of(&pairs, punches[3].id()), Some(PunchRole::Saida));
        assert!(
            pairs
                .iter()
                .all(|pair| pair.day().to_string() == "2026-10-16")
        );
    }

    #[test]
    fn an_entrada_open_for_more_than_a_day_is_incomplete_and_counts_nothing() {
        let punches = [
            punch("2026-10-16T07:58:00"),
            punch("2026-10-16T11:30:00"),
            punch("2026-10-16T13:00:00"),
        ];

        let pairs = pairs(&punches, brasilia("2026-10-17T13:00:01"));

        assert_eq!(
            summary(&pairs),
            [
                (
                    at("2026-10-16T07:58:00"),
                    Some(at("2026-10-16T11:30:00")),
                    212,
                    false,
                    false
                ),
                (at("2026-10-16T13:00:00"), None, 0, false, true),
            ]
        );
        assert!(!pairs[1].in_progress());
    }

    #[test]
    fn an_entrada_open_for_less_than_a_day_is_in_progress() {
        let punches = [punch("2026-10-16T13:00:00")];

        let pairs = pairs(&punches, brasilia("2026-10-17T13:00:00"));

        assert!(pairs[0].in_progress());
        assert!(!pairs[0].incomplete());
    }

    #[test]
    fn a_forgotten_saida_makes_a_long_pair_until_it_is_added() {
        let mut punches = vec![
            punch("2026-10-16T07:58:00"),
            punch("2026-10-16T11:30:00"),
            punch("2026-10-16T13:00:00"),
            punch("2026-10-17T07:00:00"),
        ];
        let now = brasilia("2026-10-17T09:00:00");

        let before = pairs(&punches, now);
        punches.push(punch("2026-10-16T17:30:00"));
        let after = pairs(&punches, now);

        assert_eq!(before[1].minutes(), 18 * 60);
        assert!(before[1].long());
        assert_eq!(before[1].day().to_string(), "2026-10-16");
        let day: i64 = after
            .iter()
            .filter(|pair| pair.day().to_string() == "2026-10-16")
            .map(Pair::minutes)
            .sum();
        assert_eq!(day, 8 * 60 + 2);
        assert_eq!(after[2].entrada().at, brasilia("2026-10-17T07:00:00"));
        assert!(after[2].in_progress());
    }

    #[test]
    fn a_fourteen_hour_shift_counts_in_full_with_the_long_mark() {
        let punches = [punch("2026-10-16T06:00:00"), punch("2026-10-16T20:00:00")];

        let pairs = pairs(&punches, brasilia("2026-10-17T09:00:00"));

        assert_eq!(pairs[0].minutes(), 14 * 60);
        assert!(pairs[0].long());
    }

    #[test]
    fn twelve_hours_exactly_is_not_long() {
        let punches = [punch("2026-10-16T06:00:00"), punch("2026-10-16T18:00:59")];

        let pairs = pairs(&punches, brasilia("2026-10-17T09:00:00"));

        assert_eq!(pairs[0].minutes(), 12 * 60);
        assert!(!pairs[0].long());
    }

    #[test]
    fn a_night_shift_counts_on_the_day_of_its_entrada() {
        let punches = [punch("2026-10-31T22:00:00"), punch("2026-11-01T06:00:00")];

        let pairs = pairs(&punches, brasilia("2026-11-02T09:00:00"));

        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].minutes(), 8 * 60);
        assert_eq!(pairs[0].day().to_string(), "2026-10-31");
    }

    #[test]
    fn a_punch_more_than_a_day_after_the_entrada_starts_a_new_pair() {
        let punches = [punch("2026-10-16T07:00:00"), punch("2026-10-17T07:01:00")];

        let pairs = pairs(&punches, brasilia("2026-10-17T08:00:00"));

        assert_eq!(pairs.len(), 2);
        assert!(pairs[0].incomplete());
        assert_eq!(role_of(&pairs, punches[1].id()), Some(PunchRole::Entrada));
    }

    #[test]
    fn a_saida_up_to_a_day_after_closes_the_entrada() {
        let punches = [punch("2026-10-16T07:00:00"), punch("2026-10-17T07:00:00")];

        let pairs = pairs(&punches, brasilia("2026-10-17T08:00:00"));

        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].minutes(), 24 * 60);
    }

    #[test]
    fn hours_truncate_both_ends_to_the_minute() {
        let punches = [punch("2026-10-16T07:58:59"), punch("2026-10-16T11:30:01")];

        let pairs = pairs(&punches, brasilia("2026-10-17T08:00:00"));

        assert_eq!(pairs[0].minutes(), 212);
    }

    #[test]
    fn disregarded_punches_leave_the_pairs() {
        let mut punches = vec![
            punch("2026-10-16T07:58:00"),
            punch("2026-10-16T08:00:00"),
            punch("2026-10-16T11:30:00"),
        ];
        punches[1].disregard().unwrap();

        let pairs = pairs(&punches, brasilia("2026-10-17T08:00:00"));

        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].minutes(), 212);
        assert_eq!(role_of(&pairs, punches[1].id()), None);
    }

    #[test]
    fn a_punch_one_second_past_the_window_starts_a_new_pair_and_the_same_second_closes() {
        let now = brasilia("2026-10-18T12:00:00");
        let closing = [punch("2026-10-16T07:00:30"), punch("2026-10-17T07:00:30")];
        let past = [punch("2026-10-16T07:00:30"), punch("2026-10-17T07:00:31")];

        let closed = pairs(&closing, now);
        let split = pairs(&past, now);

        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].minutes(), 24 * 60);
        assert_eq!(split.len(), 2);
        assert!(split[0].incomplete());
        assert_eq!(split[0].minutes(), 0);
        assert_eq!(role_of(&split, past[1].id()), Some(PunchRole::Entrada));
    }

    #[test]
    fn twelve_hours_and_one_minute_is_long_and_counts_in_full() {
        let punches = [punch("2026-10-16T06:00:00"), punch("2026-10-16T18:01:00")];

        let pairs = pairs(&punches, brasilia("2026-10-17T09:00:00"));

        assert_eq!(pairs[0].minutes(), 12 * 60 + 1);
        assert!(pairs[0].long());
    }

    #[test]
    fn a_punch_after_a_saida_is_an_entrada_even_inside_the_window_of_the_previous_entrada() {
        let punches = [
            punch("2026-10-16T08:00:00"),
            punch("2026-10-16T12:00:00"),
            punch("2026-10-16T20:00:00"),
            punch("2026-10-17T04:00:00"),
        ];

        let pairs = pairs(&punches, brasilia("2026-10-17T09:00:00"));

        assert_eq!(pairs.len(), 2);
        assert_eq!((pairs[0].minutes(), pairs[1].minutes()), (240, 480));
        assert_eq!(pairs[1].day().to_string(), "2026-10-16");
        assert_eq!(role_of(&pairs, punches[2].id()), Some(PunchRole::Entrada));
        assert_eq!(role_of(&pairs, punches[3].id()), Some(PunchRole::Saida));
    }

    #[test]
    fn brasilias_midnight_not_utcs_splits_the_days() {
        let punches = [
            punch("2026-10-16T23:59:59"),
            punch("2026-10-17T00:00:00"),
            punch("2026-10-17T00:00:01"),
        ];

        let pairs = pairs(&punches, brasilia("2026-10-17T00:10:00"));

        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0].day().to_string(), "2026-10-16");
        assert_eq!(pairs[0].minutes(), 1);
        assert_eq!(pairs[1].day().to_string(), "2026-10-17");
        assert!(pairs[1].in_progress());
    }

    #[test]
    fn the_order_of_the_input_does_not_matter() {
        let punches = [
            punch("2026-10-16T07:58:00"),
            punch("2026-10-16T11:30:00"),
            punch("2026-10-16T13:00:00"),
            punch("2026-10-16T17:32:00"),
        ];
        let mut shuffled = vec![
            punches[2].clone(),
            punches[0].clone(),
            punches[3].clone(),
            punches[1].clone(),
        ];
        let now = brasilia("2026-10-17T08:00:00");

        let sorted = pairs(&punches, now);
        let unsorted = pairs(&shuffled, now);
        shuffled.reverse();
        let reversed = pairs(&shuffled, now);

        assert_eq!(sorted, unsorted);
        assert_eq!(sorted, reversed);
    }

    #[test]
    fn an_employee_without_punches_has_no_pair() {
        let none: [TimePunch; 0] = [];

        assert!(pairs(&none, brasilia("2026-10-17T08:00:00")).is_empty());
    }

    #[test]
    fn only_disregarded_punches_leave_nothing_to_pair() {
        let mut punches = vec![punch("2026-10-16T07:58:00"), punch("2026-10-16T11:30:00")];
        for punch in &mut punches {
            punch.disregard().unwrap();
        }

        assert!(pairs(&punches, brasilia("2026-10-17T08:00:00")).is_empty());
    }

    #[test]
    fn a_long_run_of_punches_alternates_entrada_and_saida_across_days() {
        let punches = [
            punch("2026-10-12T07:00:00"),
            punch("2026-10-12T16:00:00"),
            punch("2026-10-13T07:00:00"),
            punch("2026-10-13T16:00:00"),
            punch("2026-10-14T07:00:00"),
            punch("2026-10-14T16:00:00"),
            punch("2026-10-15T07:00:00"),
        ];

        let pairs = pairs(&punches, brasilia("2026-10-15T09:00:00"));

        assert_eq!(pairs.len(), 4);
        assert_eq!(pairs.iter().map(Pair::minutes).sum::<i64>(), 3 * 9 * 60);
        assert!(pairs[3].in_progress());
        assert_eq!(pairs[3].saida(), None);
    }
}
