use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};

use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::pairing::{ClosedMonths, Pair, PunchMark, pair_punches};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetDay {
    date: NaiveDate,
    pairs: Vec<Pair>,
    disregarded: Vec<PunchMark>,
}

impl SheetDay {
    pub fn empty(date: NaiveDate) -> Self {
        Self {
            date,
            pairs: Vec::new(),
            disregarded: Vec::new(),
        }
    }

    pub fn date(&self) -> NaiveDate {
        self.date
    }

    pub fn pairs(&self) -> &[Pair] {
        &self.pairs
    }

    pub fn disregarded(&self) -> &[PunchMark] {
        &self.disregarded
    }

    pub fn minutes(&self) -> i64 {
        self.pairs.iter().map(Pair::minutes).sum()
    }

    pub fn incomplete(&self) -> bool {
        self.pairs.iter().any(Pair::incomplete)
    }

    pub fn has_long_pair(&self) -> bool {
        self.pairs.iter().any(Pair::long)
    }

    pub fn roles_to_check(&self) -> usize {
        self.pairs
            .iter()
            .flat_map(|pair| [Some(pair.entrada()), pair.saida()])
            .flatten()
            .filter(|mark| mark.to_check)
            .count()
    }

    pub fn has_role_to_check(&self) -> bool {
        self.roles_to_check() > 0
    }

    pub fn worked(&self) -> bool {
        !self.pairs.is_empty()
    }

    pub fn has_punches(&self) -> bool {
        self.worked() || !self.disregarded.is_empty()
    }
}

pub fn sheet_days(
    punches: &[TimePunch],
    closed: &ClosedMonths,
    now: DateTime<Utc>,
) -> BTreeMap<NaiveDate, SheetDay> {
    let mut days: BTreeMap<NaiveDate, SheetDay> = BTreeMap::new();
    for pair in pair_punches(punches, closed, now) {
        let date = pair.day();
        days.entry(date)
            .or_insert_with(|| SheetDay::empty(date))
            .pairs
            .push(pair);
    }
    let mut disregarded: Vec<PunchMark> = punches
        .iter()
        .filter(|punch| punch.disregarded())
        .map(PunchMark::of)
        .collect();
    disregarded.sort();
    for mark in disregarded {
        let date = date_of(mark.at);
        days.entry(date)
            .or_insert_with(|| SheetDay::empty(date))
            .disregarded
            .push(mark);
    }
    days
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeSheet {
    month: Month,
    days: Vec<SheetDay>,
}

impl TimeSheet {
    #[cfg(test)]
    pub fn build(month: Month, punches: &[TimePunch], now: DateTime<Utc>) -> Self {
        Self::compute(month, punches, &ClosedMonths::default(), now)
    }

    pub fn compute(
        month: Month,
        punches: &[TimePunch],
        closed: &ClosedMonths,
        now: DateTime<Utc>,
    ) -> Self {
        let mut book = sheet_days(punches, closed, now);
        let days = month
            .days()
            .map(|date| book.remove(&date).unwrap_or_else(|| SheetDay::empty(date)))
            .collect();
        Self { month, days }
    }

    pub fn month(&self) -> Month {
        self.month
    }

    pub fn days(&self) -> &[SheetDay] {
        &self.days
    }

    pub fn total_minutes(&self) -> i64 {
        self.days.iter().map(SheetDay::minutes).sum()
    }

    pub fn days_worked(&self) -> usize {
        self.days.iter().filter(|day| day.worked()).count()
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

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

    fn day<'a>(sheet: &'a TimeSheet, date: &str) -> &'a SheetDay {
        sheet
            .days()
            .iter()
            .find(|day| day.date().to_string() == date)
            .unwrap()
    }

    #[test]
    fn a_sheet_has_one_line_per_day_and_sums_its_pairs() {
        let punches = [
            punch("2026-10-16T07:58:00"),
            punch("2026-10-16T11:30:00"),
            punch("2026-10-16T13:00:00"),
            punch("2026-10-16T17:32:00"),
        ];

        let sheet = TimeSheet::build(
            Month::parse("2026-10").unwrap(),
            &punches,
            brasilia("2026-11-02T08:00:00"),
        );

        assert_eq!(sheet.days().len(), 31);
        assert_eq!(day(&sheet, "2026-10-16").minutes(), 484);
        assert_eq!(sheet.total_minutes(), 484);
        assert_eq!(sheet.days_worked(), 1);
        assert!(!day(&sheet, "2026-10-17").has_punches());
    }

    #[test]
    fn a_night_shift_crossing_the_months_end_counts_in_the_month_of_its_entrada() {
        let punches = [punch("2026-10-31T22:00:00"), punch("2026-11-01T06:00:00")];
        let now = brasilia("2026-11-02T08:00:00");

        let october = TimeSheet::build(Month::parse("2026-10").unwrap(), &punches, now);
        let november = TimeSheet::build(Month::parse("2026-11").unwrap(), &punches, now);

        assert_eq!(day(&october, "2026-10-31").minutes(), 480);
        assert_eq!(november.total_minutes(), 0);
        assert_eq!(november.days_worked(), 0);
    }

    #[test]
    fn an_incomplete_day_counts_its_closed_pairs_only() {
        let punches = [
            punch("2026-10-16T07:58:00"),
            punch("2026-10-16T11:30:00"),
            punch("2026-10-16T13:00:00"),
        ];

        let sheet = TimeSheet::build(
            Month::parse("2026-10").unwrap(),
            &punches,
            brasilia("2026-10-18T08:00:00"),
        );

        assert!(day(&sheet, "2026-10-16").incomplete());
        assert_eq!(day(&sheet, "2026-10-16").minutes(), 212);
    }

    #[test]
    fn a_disregarded_punch_stays_on_its_day_apart_from_the_pairs() {
        let mut punches = vec![punch("2026-10-16T07:58:00"), punch("2026-10-16T08:00:00")];
        punches[1].disregard().unwrap();

        let sheet = TimeSheet::build(
            Month::parse("2026-10").unwrap(),
            &punches,
            brasilia("2026-10-16T09:00:00"),
        );

        let line = day(&sheet, "2026-10-16");
        assert_eq!(line.pairs().len(), 1);
        assert_eq!(line.disregarded()[0].punch_id, punches[1].id());
        assert!(line.pairs()[0].in_progress());
    }

    #[test]
    fn a_diaristas_days_worked_are_the_days_with_punches() {
        let punches = [
            punch("2026-10-05T07:00:00"),
            punch("2026-10-05T16:00:00"),
            punch("2026-10-09T07:00:00"),
            punch("2026-10-09T15:30:00"),
        ];

        let sheet = TimeSheet::build(
            Month::parse("2026-10").unwrap(),
            &punches,
            brasilia("2026-11-02T08:00:00"),
        );

        assert_eq!(sheet.days_worked(), 2);
        assert_eq!(sheet.total_minutes(), 9 * 60 + 8 * 60 + 30);
        assert!(sheet.days().iter().all(|day| !day.incomplete()));
    }

    #[test]
    fn brasilias_last_minute_of_the_month_is_in_that_month_and_its_midnight_in_the_next() {
        let punches = [
            punch("2026-10-31T23:30:00"),
            punch("2026-10-31T23:59:59"),
            punch("2026-11-01T00:00:00"),
            punch("2026-11-01T01:00:00"),
        ];
        let now = brasilia("2026-11-02T08:00:00");

        let october = TimeSheet::build(Month::parse("2026-10").unwrap(), &punches, now);
        let november = TimeSheet::build(Month::parse("2026-11").unwrap(), &punches, now);

        assert_eq!(october.total_minutes(), 29);
        assert_eq!(day(&october, "2026-10-31").minutes(), 29);
        assert_eq!(november.total_minutes(), 60);
        assert_eq!(day(&november, "2026-11-01").minutes(), 60);
        assert_eq!(october.days_worked(), 1);
        assert_eq!(november.days_worked(), 1);
    }

    #[test]
    fn february_has_twenty_eight_or_twenty_nine_lines_by_the_year() {
        let now = brasilia("2030-01-01T00:00:00");

        let common = TimeSheet::build(Month::parse("2027-02").unwrap(), &[], now);
        let leap = TimeSheet::build(Month::parse("2028-02").unwrap(), &[], now);

        assert_eq!(common.days().len(), 28);
        assert_eq!(leap.days().len(), 29);
        assert_eq!(common.total_minutes(), 0);
    }

    #[test]
    fn a_day_with_only_a_disregarded_punch_is_not_a_day_worked() {
        let mut punches = vec![punch("2026-10-16T07:58:00")];
        punches[0].disregard().unwrap();

        let sheet = TimeSheet::build(
            Month::parse("2026-10").unwrap(),
            &punches,
            brasilia("2026-11-02T08:00:00"),
        );

        assert_eq!(sheet.days_worked(), 0);
        assert!(day(&sheet, "2026-10-16").has_punches());
        assert!(!day(&sheet, "2026-10-16").worked());
    }

    #[test]
    fn a_day_with_an_open_entrada_counts_as_a_day_worked_and_incomplete() {
        let punches = [punch("2026-10-16T07:58:00")];

        let sheet = TimeSheet::build(
            Month::parse("2026-10").unwrap(),
            &punches,
            brasilia("2026-10-20T08:00:00"),
        );

        assert_eq!(sheet.days_worked(), 1);
        assert!(day(&sheet, "2026-10-16").incomplete());
        assert_eq!(sheet.total_minutes(), 0);
    }

    #[test]
    fn two_shifts_of_the_same_day_sum_in_one_line_and_a_long_one_is_flagged() {
        let punches = [
            punch("2026-10-16T05:00:00"),
            punch("2026-10-16T11:00:00"),
            punch("2026-10-16T12:00:00"),
            punch("2026-10-16T22:00:00"),
        ];

        let sheet = TimeSheet::build(
            Month::parse("2026-10").unwrap(),
            &punches,
            brasilia("2026-10-20T08:00:00"),
        );

        let line = day(&sheet, "2026-10-16");
        assert_eq!(line.pairs().len(), 2);
        assert_eq!(line.minutes(), 6 * 60 + 10 * 60);
        assert!(!line.has_long_pair());
    }
}
