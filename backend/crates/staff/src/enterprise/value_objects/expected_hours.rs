use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate};
use shared_kernel::calendar::national_holidays;

use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::work_schedule::WorkSchedule;
use crate::enterprise::value_objects::month::Month;

/// What one day expects; the default is a day with nothing to compare.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExpectedDay {
    pub minutes: Option<i64>,
    pub holiday: bool,
}

/// The hours expected of an employee: his schedules, within his employment.
pub struct ExpectedHours<'a> {
    employee: &'a Employee,
    schedules: Vec<WorkSchedule>,
}

impl<'a> ExpectedHours<'a> {
    pub fn new(employee: &'a Employee, mut schedules: Vec<WorkSchedule>) -> Self {
        schedules.sort_by_key(WorkSchedule::starts_on);
        Self {
            employee,
            schedules,
        }
    }

    /// One per day of the month.
    pub fn of_month(&self, month: Month) -> Vec<ExpectedDay> {
        let holidays = national_holidays(month.first_day().year()).unwrap_or_default();
        month.days().map(|date| self.on(date, &holidays)).collect()
    }

    fn on(&self, date: NaiveDate, holidays: &BTreeSet<NaiveDate>) -> ExpectedDay {
        let in_force = self
            .schedules
            .iter()
            .rev()
            .find(|schedule| schedule.starts_on() <= date)
            .filter(|schedule| !schedule.ends_the_hours() && self.employee.works_on(date));
        let Some(schedule) = in_force else {
            return ExpectedDay::default();
        };
        let holiday = holidays.contains(&date);
        let minutes = if holiday {
            0
        } else {
            schedule.minutes_on(date)
        };
        ExpectedDay {
            minutes: Some(minutes),
            holiday,
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::entities::employee::NewEmployee;

    const FULL_WEEK: [i32; 7] = [480, 480, 480, 480, 480, 240, 0];

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn employee(admitted_on: &str) -> Employee {
        Employee::new(NewEmployee {
            company_id: Uuid::nil(),
            partner_id: Uuid::nil(),
            kind: Some("registered"),
            user_id: None,
            job_title: Some("Operadora"),
            admitted_on: Some(date(admitted_on)),
            notes: None,
        })
        .unwrap()
    }

    fn schedule(starts_on: &str, minutes: &[i32]) -> WorkSchedule {
        WorkSchedule::new(Uuid::nil(), Uuid::nil(), date(starts_on), minutes).unwrap()
    }

    fn of_month(
        employee: &Employee,
        schedules: Vec<WorkSchedule>,
        month: &str,
    ) -> Vec<ExpectedDay> {
        ExpectedHours::new(employee, schedules).of_month(Month::parse(month).unwrap())
    }

    fn minutes(expected: &[ExpectedDay], day: usize) -> Option<i64> {
        expected[day - 1].minutes
    }

    #[test]
    fn a_month_expects_its_weekdays_and_nothing_on_a_national_holiday() {
        let october = of_month(
            &employee("2024-03-01"),
            vec![schedule("2026-10-01", &FULL_WEEK)],
            "2026-10",
        );

        assert_eq!(october.len(), 31);
        assert_eq!(
            october.iter().filter_map(|day| day.minutes).sum::<i64>(),
            188 * 60
        );
        assert_eq!(minutes(&october, 12), Some(0));
        assert!(october[11].holiday);
        assert_eq!(october.iter().filter(|day| day.holiday).count(), 1);
    }

    #[test]
    fn the_latest_schedule_already_started_is_in_force_whatever_their_order() {
        let october = of_month(
            &employee("2024-03-01"),
            vec![
                schedule("2026-10-19", &[450, 450, 450, 450, 450, 240, 0]),
                schedule("2026-10-05", &FULL_WEEK),
            ],
            "2026-10",
        );

        assert_eq!(minutes(&october, 2), None);
        assert_eq!(minutes(&october, 16), Some(480));
        assert_eq!(minutes(&october, 18), Some(0));
        assert_eq!(minutes(&october, 19), Some(450));
    }

    #[test]
    fn a_schedule_at_zero_ends_the_expected_hours_and_the_holidays() {
        let november = of_month(
            &employee("2024-03-01"),
            vec![
                schedule("2026-10-01", &FULL_WEEK),
                schedule("2026-11-01", &[0; 7]),
            ],
            "2026-11",
        );

        assert_eq!(november, vec![ExpectedDay::default(); 30]);
    }

    #[test]
    fn nothing_is_expected_before_the_admission_or_after_the_termination() {
        let mut rita = employee("2026-10-06");
        rita.change_termination(Some(date("2026-10-20")));

        let october = of_month(&rita, vec![schedule("2026-01-01", &FULL_WEEK)], "2026-10");

        assert_eq!(minutes(&october, 5), None);
        assert_eq!(minutes(&october, 6), Some(480));
        assert_eq!(minutes(&october, 20), Some(480));
        assert_eq!(minutes(&october, 21), None);
    }
}
