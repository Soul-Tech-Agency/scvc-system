use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};

use crate::enterprise::entities::time_punch::TimePunch;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::expected_hours::{ExpectedDay, ExpectedHours};
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::pairing::{ClosedMonths, Pair, PunchMark, pair_punches};

/// What explains a day, or asks about it; a sheet counts them in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DaySituation {
    Holiday,
    /// Hours expected and no punch, on a day already over: "Sem marcação", never "Falta".
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetDay {
    date: NaiveDate,
    pairs: Vec<Pair>,
    disregarded: Vec<PunchMark>,
    expected: ExpectedDay,
    over: bool,
}

impl SheetDay {
    pub fn empty(date: NaiveDate) -> Self {
        Self {
            date,
            pairs: Vec::new(),
            disregarded: Vec::new(),
            expected: ExpectedDay::default(),
            over: false,
        }
    }

    /// Compared with what the day expects once it is over: before `today`, and with no pair in
    /// progress.
    fn expecting(self, expected: ExpectedDay, today: NaiveDate) -> Self {
        Self {
            over: self.date < today && !self.pairs.iter().any(Pair::in_progress),
            expected,
            ..self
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

    /// `None`: nothing to compare on that day.
    pub fn expected_minutes(&self) -> Option<i64> {
        self.expected.minutes
    }

    pub fn difference_minutes(&self) -> Option<i64> {
        self.expected
            .minutes
            .filter(|_| self.over)
            .map(|expected| self.minutes() - expected)
    }

    pub fn situation(&self) -> Option<DaySituation> {
        let expects = self.expected.minutes.is_some_and(|expected| expected > 0);
        if self.expected.holiday {
            Some(DaySituation::Holiday)
        } else if expects && self.over && !self.worked() {
            Some(DaySituation::Missing)
        } else {
            None
        }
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

/// The days already over, summed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetTotals {
    pub until: NaiveDate,
    pub hours: SheetHours,
    pub situations: BTreeMap<DaySituation, usize>,
}

/// Of the days with expected hours only, so the difference is worked less expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SheetHours {
    pub from: NaiveDate,
    pub expected_minutes: i64,
    pub worked_minutes: i64,
}

impl SheetHours {
    fn of(days: &[SheetDay]) -> Option<Self> {
        let compared: Vec<(&SheetDay, i64)> = days
            .iter()
            .filter_map(|day| Some((day, day.expected.minutes?)))
            .collect();
        Some(Self {
            from: compared.first()?.0.date,
            expected_minutes: compared.iter().map(|(_, expected)| expected).sum(),
            worked_minutes: compared.iter().map(|(day, _)| day.minutes()).sum(),
        })
    }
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

    pub fn expecting(self, expected: &ExpectedHours<'_>, today: NaiveDate) -> Self {
        let days = self
            .days
            .into_iter()
            .zip(expected.of_month(self.month))
            .map(|(day, expected)| day.expecting(expected, today))
            .collect();
        Self {
            month: self.month,
            days,
        }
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

    /// Up to the last day already over; `None` when nothing was expected until then.
    pub fn totals(&self) -> Option<SheetTotals> {
        let over = self.days.split(|day| !day.over).next()?;
        let mut situations: BTreeMap<DaySituation, usize> = BTreeMap::new();
        for situation in over.iter().filter_map(SheetDay::situation) {
            *situations.entry(situation).or_default() += 1;
        }
        Some(SheetTotals {
            until: over.last()?.date,
            hours: SheetHours::of(over)?,
            situations,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::entities::employee::{Employee, NewEmployee};
    use crate::enterprise::entities::time_punch::TimePunchRecord;
    use crate::enterprise::entities::work_schedule::WorkSchedule;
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

    /// October of someone expected 8h00 from Monday to Friday and 4h00 on Saturdays since
    /// `starts_on`.
    fn october_expecting(starts_on: &str, punches: &[TimePunch], now: &str) -> TimeSheet {
        let rita = Employee::new(NewEmployee {
            company_id: Uuid::nil(),
            partner_id: Uuid::nil(),
            kind: Some("registered"),
            user_id: None,
            job_title: Some("Operadora"),
            admitted_on: "2024-03-01".parse().ok(),
            notes: None,
        })
        .unwrap();
        let schedule = WorkSchedule::new(
            Uuid::nil(),
            rita.id(),
            starts_on.parse().unwrap(),
            &[480, 480, 480, 480, 480, 240, 0],
        )
        .unwrap();
        let now = brasilia(now);
        TimeSheet::build(Month::parse("2026-10").unwrap(), punches, now)
            .expecting(&ExpectedHours::new(&rita, vec![schedule]), date_of(now))
    }

    #[test]
    fn a_day_over_shows_the_worked_less_the_expected_and_what_explains_it() {
        let mut punches = vec![
            punch("2026-10-16T07:58:00"),
            punch("2026-10-16T11:30:00"),
            punch("2026-10-16T13:00:00"),
            punch("2026-10-16T17:32:00"),
            punch("2026-10-12T08:00:00"),
            punch("2026-10-12T13:00:00"),
            punch("2026-10-13T08:00:00"),
        ];
        punches[6].disregard().unwrap();

        let sheet = october_expecting("2026-10-01", &punches, "2026-11-03T09:00:00");

        let line = |date| {
            let day = day(&sheet, date);
            (
                day.expected_minutes(),
                day.difference_minutes(),
                day.situation(),
            )
        };
        let missing = Some(DaySituation::Missing);
        assert_eq!(line("2026-10-16"), (Some(480), Some(4), None));
        assert_eq!(
            line("2026-10-12"),
            (Some(0), Some(300), Some(DaySituation::Holiday))
        );
        assert_eq!(line("2026-10-13"), (Some(480), Some(-480), missing));
        assert_eq!(line("2026-10-17"), (Some(240), Some(-240), missing));
        assert_eq!(line("2026-10-18"), (Some(0), Some(0), None));
    }

    #[test]
    fn an_incomplete_day_is_compared_by_its_closed_pairs() {
        let punches = [
            punch("2026-10-16T07:58:00"),
            punch("2026-10-16T11:30:00"),
            punch("2026-10-16T13:00:00"),
        ];

        let sheet = october_expecting("2026-10-01", &punches, "2026-11-03T09:00:00");

        let line = day(&sheet, "2026-10-16");
        assert!(line.incomplete());
        assert_eq!(line.difference_minutes(), Some(212 - 480));
        assert_eq!(line.situation(), None);
    }

    #[test]
    fn the_total_goes_until_yesterday_and_today_and_the_coming_days_have_no_difference() {
        let punches = [
            punch("2026-10-15T08:00:00"),
            punch("2026-10-15T16:00:00"),
            punch("2026-10-16T07:58:00"),
        ];

        let sheet = october_expecting("2026-10-01", &punches, "2026-10-16T10:00:00");

        for date in ["2026-10-16", "2026-10-19"] {
            assert_eq!(day(&sheet, date).expected_minutes(), Some(480));
            assert_eq!(day(&sheet, date).difference_minutes(), None);
            assert_eq!(day(&sheet, date).situation(), None);
        }
        let totals = sheet.totals().unwrap();
        assert_eq!(totals.until.to_string(), "2026-10-15");
        assert_eq!(totals.hours.from.to_string(), "2026-10-01");
        assert_eq!(totals.hours.expected_minutes, 88 * 60);
        assert_eq!(totals.hours.worked_minutes, 8 * 60);
        assert_eq!(
            totals.situations,
            BTreeMap::from([(DaySituation::Holiday, 1), (DaySituation::Missing, 11)])
        );
    }

    #[test]
    fn a_shift_in_progress_since_yesterday_keeps_yesterday_out_of_the_total() {
        let punches = [punch("2026-10-15T22:00:00")];

        let sheet = october_expecting("2026-10-01", &punches, "2026-10-16T05:00:00");

        assert_eq!(day(&sheet, "2026-10-15").difference_minutes(), None);
        let totals = sheet.totals().unwrap();
        assert_eq!(totals.until.to_string(), "2026-10-14");
        assert_eq!(totals.hours.expected_minutes, 80 * 60);
    }

    #[test]
    fn hours_worked_before_the_first_schedule_stay_out_of_the_compared_total() {
        let punches = [
            punch("2026-10-14T08:00:00"),
            punch("2026-10-14T16:00:00"),
            punch("2026-10-15T08:00:00"),
            punch("2026-10-15T17:00:00"),
        ];

        let sheet = october_expecting("2026-10-15", &punches, "2026-10-16T10:00:00");

        assert_eq!(sheet.total_minutes(), 17 * 60);
        assert_eq!(day(&sheet, "2026-10-14").difference_minutes(), None);
        let hours = sheet.totals().unwrap().hours;
        assert_eq!(hours.from.to_string(), "2026-10-15");
        assert_eq!((hours.expected_minutes, hours.worked_minutes), (480, 540));
    }

    #[test]
    fn a_sheet_with_nothing_expected_until_yesterday_has_no_totals() {
        let punches = [punch("2026-10-16T07:58:00"), punch("2026-10-16T17:32:00")];
        let now = brasilia("2026-11-03T09:00:00");

        let without_a_schedule = TimeSheet::build(Month::parse("2026-10").unwrap(), &punches, now);
        let on_the_first_day = october_expecting("2026-10-01", &[], "2026-10-01T10:00:00");

        assert_eq!(without_a_schedule.totals(), None);
        assert_eq!(
            day(&without_a_schedule, "2026-10-13").expected_minutes(),
            None
        );
        assert_eq!(day(&without_a_schedule, "2026-10-13").situation(), None);
        assert_eq!(on_the_first_day.totals(), None);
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
