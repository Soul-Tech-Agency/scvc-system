use std::collections::BTreeMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::value_objects::calendar::{date_of, to_the_minute};
use crate::enterprise::value_objects::month::Month;

const WINDOW_HOURS: i64 = 24;
const LONG_MINUTES: i64 = 12 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PunchMark {
    pub at: DateTime<Utc>,
    pub punch_id: Uuid,
    /// Its role was picked by the employee, and the office hasn't checked it.
    pub to_check: bool,
}

impl PunchMark {
    pub fn of(punch: &TimePunch) -> Self {
        Self {
            at: punch.punched_at(),
            punch_id: punch.id(),
            to_check: punch.role_to_check(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PunchRole {
    Entrada,
    Saida,
}

impl PunchRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Entrada => "entrada",
            Self::Saida => "saida",
        }
    }

    pub fn parse(text: &str) -> Result<Self, DomainError> {
        match text {
            "entrada" => Ok(Self::Entrada),
            "saida" => Ok(Self::Saida),
            _ => Err(DomainError::Invalid {
                field: "role",
                message: "Informe Entrada ou Saída.".to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    entrada: PunchMark,
    saida: Option<PunchMark>,
    minutes: i64,
    long: bool,
    in_progress: bool,
    incomplete: bool,
    without_entrada: bool,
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
            without_entrada: false,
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
            without_entrada: false,
        }
    }

    /// A Saída the employee picked with no Entrada to close: it stands in the Entrada's place.
    fn lone_saida(saida: PunchMark) -> Self {
        Self {
            without_entrada: true,
            ..Self::open(saida, false)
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

    pub fn without_entrada(&self) -> bool {
        self.without_entrada
    }

    pub fn day(&self) -> NaiveDate {
        date_of(self.entrada.at)
    }

    pub fn crosses_midnight(&self) -> bool {
        self.saida
            .is_some_and(|saida| date_of(saida.at) != self.day())
    }

    pub fn role_of(&self, punch_id: Uuid) -> Option<PunchRole> {
        if self.entrada.punch_id == punch_id {
            Some(if self.without_entrada {
                PunchRole::Saida
            } else {
                PunchRole::Entrada
            })
        } else if self.saida.is_some_and(|saida| saida.punch_id == punch_id) {
            Some(PunchRole::Saida)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClosedMonths {
    closed_at: BTreeMap<Month, DateTime<Utc>>,
    exempt: Option<Uuid>,
}

impl ClosedMonths {
    pub fn new(closings: impl IntoIterator<Item = (Month, DateTime<Utc>)>) -> Self {
        Self {
            closed_at: closings.into_iter().collect(),
            exempt: None,
        }
    }

    pub fn exempting(self, punch_id: Uuid) -> Self {
        Self {
            exempt: Some(punch_id),
            ..self
        }
    }

    pub fn months(&self) -> Vec<Month> {
        self.closed_at.keys().copied().collect()
    }

    pub fn contains(&self, month: Month) -> bool {
        self.closed_at.contains_key(&month)
    }

    fn keeps_open(&self, entrada: PunchMark, next: &Next) -> bool {
        Some(next.mark.punch_id) != self.exempt
            && self
                .closed_at
                .get(&Month::of(date_of(entrada.at)))
                .is_some_and(|closed_at| next.created_at > *closed_at)
    }
}

struct Next {
    mark: PunchMark,
    created_at: DateTime<Utc>,
    decided: Option<PunchRole>,
}

#[cfg(test)]
pub fn pairs<'a>(
    punches: impl IntoIterator<Item = &'a TimePunch>,
    now: DateTime<Utc>,
) -> Vec<Pair> {
    pair_punches(punches, &ClosedMonths::default(), now)
}

pub fn pair_punches<'a>(
    punches: impl IntoIterator<Item = &'a TimePunch>,
    closed: &ClosedMonths,
    now: DateTime<Utc>,
) -> Vec<Pair> {
    let mut punches: Vec<Next> = punches
        .into_iter()
        .filter(|punch| !punch.disregarded())
        .map(|punch| Next {
            mark: PunchMark::of(punch),
            created_at: punch.created_at(),
            decided: punch.decided_role(),
        })
        .collect();
    punches.sort_by_key(|next| {
        (
            next.mark.at,
            Some(next.mark.punch_id) != closed.exempt,
            next.mark.punch_id,
        )
    });

    let mut pairs = Vec::new();
    let mut open: Option<PunchMark> = None;
    for next in punches {
        let mark = next.mark;
        match open.take() {
            Some(entrada)
                if next.decided != Some(PunchRole::Entrada)
                    && within_window(entrada, mark)
                    && !closed.keeps_open(entrada, &next) =>
            {
                pairs.push(Pair::closed(entrada, mark));
            }
            unclosed => {
                pairs.extend(unclosed.map(|entrada| Pair::open(entrada, false)));
                if next.decided == Some(PunchRole::Saida) {
                    pairs.push(Pair::lone_saida(mark));
                } else {
                    open = Some(mark);
                }
            }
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
            choice: None,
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
        assert!(!pairs[0].crosses_midnight());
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
        assert!(pairs[0].crosses_midnight());
        assert!(!pairs[0].long());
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

    fn october_closed_at(at: &str) -> ClosedMonths {
        ClosedMonths::new([(Month::parse("2026-10").unwrap(), brasilia(at))])
    }

    #[test]
    fn a_punch_recorded_after_its_entradas_month_closed_starts_a_new_pair() {
        let entrada = punch("2026-10-31T22:00:00");
        let next = punch("2026-11-01T06:00:00");

        let pairs = pair_punches(
            [&entrada, &next],
            &october_closed_at("2026-11-01T01:00:00"),
            brasilia("2026-11-01T07:00:00"),
        );

        assert_eq!(pairs.len(), 2);
        assert_eq!(pairs[0].saida(), None);
        assert!(pairs[0].incomplete());
        assert_eq!(pairs[0].day().to_string(), "2026-10-31");
        assert_eq!(role_of(&pairs, next.id()), Some(PunchRole::Entrada));
        assert_eq!(pairs[1].day().to_string(), "2026-11-01");
        assert!(pairs[1].in_progress());
    }

    #[test]
    fn a_punch_recorded_before_the_closing_still_closes_the_entrada() {
        let entrada = punch("2026-10-31T22:00:00");
        let next = punch("2026-11-01T00:30:00");

        let pairs = pair_punches(
            [&entrada, &next],
            &october_closed_at("2026-11-01T01:00:00"),
            brasilia("2026-11-01T07:00:00"),
        );

        assert_eq!(pairs.len(), 1);
        assert_eq!(role_of(&pairs, next.id()), Some(PunchRole::Saida));
    }

    #[test]
    fn without_the_closing_or_for_the_exempt_punch_the_pairs_are_as_usual() {
        let entrada = punch("2026-10-31T22:00:00");
        let next = punch("2026-11-01T06:00:00");
        let now = brasilia("2026-11-01T07:00:00");

        let reopened = pair_punches([&entrada, &next], &ClosedMonths::default(), now);
        let exempt = pair_punches(
            [&entrada, &next],
            &october_closed_at("2026-11-01T01:00:00").exempting(next.id()),
            now,
        );

        for pairs in [reopened, exempt] {
            assert_eq!(pairs.len(), 1);
            assert_eq!(pairs[0].minutes(), 8 * 60);
        }
    }

    #[test]
    fn the_exempt_punch_goes_first_among_punches_at_the_same_time() {
        let entrada = punch("2026-10-31T22:00:00");
        let own = punch("2026-11-01T06:00:00");
        let added = punch("2026-11-01T06:00:00");
        let closed = october_closed_at("2026-11-01T01:00:00");
        let now = brasilia("2026-11-01T07:00:00");

        let checked = pair_punches(
            [&entrada, &own, &added],
            &closed.clone().exempting(added.id()),
            now,
        );
        let shown = pair_punches([&entrada, &own, &added], &closed, now);

        assert_eq!(
            checked[0].saida().map(|saida| saida.punch_id),
            Some(added.id())
        );
        assert_eq!(shown[0].saida(), None);
        assert!(shown[0].incomplete());
    }

    fn chosen(at: &str, role: PunchRole) -> TimePunch {
        let mut punch = punch(at);
        punch.choose_role(role);
        punch
    }

    #[test]
    fn a_chosen_entrada_leaves_the_open_one_incomplete_and_takes_the_next_saida() {
        let punches = [
            punch("2026-10-16T13:00:00"),
            chosen("2026-10-17T07:00:00", PunchRole::Entrada),
            punch("2026-10-17T11:00:00"),
        ];

        let pairs = pairs(&punches, brasilia("2026-10-17T12:00:00"));

        assert_eq!(pairs.len(), 2);
        assert!(pairs[0].incomplete());
        assert_eq!(pairs[1].minutes(), 4 * 60);
        assert!(pairs[1].entrada().to_check);
        assert_eq!(role_of(&pairs, punches[1].id()), Some(PunchRole::Entrada));
        assert_eq!(role_of(&pairs, punches[2].id()), Some(PunchRole::Saida));
    }

    #[test]
    fn a_chosen_saida_without_an_entrada_counts_nothing_and_the_next_punch_starts_again() {
        let punches = [
            chosen("2026-10-16T12:00:00", PunchRole::Saida),
            punch("2026-10-16T13:00:00"),
            punch("2026-10-16T17:00:00"),
        ];

        let pairs = pairs(&punches, brasilia("2026-10-16T18:00:00"));

        assert_eq!(pairs.len(), 2);
        assert!(pairs[0].without_entrada() && pairs[0].incomplete());
        assert_eq!((pairs[0].minutes(), pairs[0].saida()), (0, None));
        assert_eq!(role_of(&pairs, punches[0].id()), Some(PunchRole::Saida));
        assert_eq!(pairs[1].minutes(), 4 * 60);
    }

    #[test]
    fn a_choice_the_office_undid_pairs_by_the_order_again() {
        let mut second = chosen("2026-10-16T11:00:00", PunchRole::Entrada);
        second
            .check_role(
                false,
                Some("Era a saída"),
                Uuid::nil(),
                brasilia("2026-10-16T12:00:00"),
            )
            .unwrap();
        let punches = [punch("2026-10-16T07:00:00"), second];

        let pairs = pairs(&punches, brasilia("2026-10-16T12:00:00"));

        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].minutes(), 4 * 60);
        assert_eq!(pairs[0].saida().map(|saida| saida.to_check), Some(false));
    }

    #[test]
    fn a_chosen_saida_never_closes_the_entrada_of_a_closed_month() {
        let entrada = punch("2026-10-31T22:00:00");
        let saida = chosen("2026-11-01T06:00:00", PunchRole::Saida);

        let pairs = pair_punches(
            [&entrada, &saida],
            &october_closed_at("2026-11-01T01:00:00"),
            brasilia("2026-11-01T07:00:00"),
        );

        assert_eq!(pairs.len(), 2);
        assert!(pairs[0].incomplete() && !pairs[0].without_entrada());
        assert!(pairs[1].without_entrada());
        assert_eq!(pairs[1].day().to_string(), "2026-11-01");
    }

    #[test]
    fn a_closed_month_holds_only_its_own_entradas() {
        let entrada = punch("2026-11-02T07:00:00");
        let next = punch("2026-11-02T11:00:00");

        let pairs = pair_punches(
            [&entrada, &next],
            &october_closed_at("2026-11-01T01:00:00"),
            brasilia("2026-11-02T12:00:00"),
        );

        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].minutes(), 4 * 60);
    }
}
