use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate};
use shared_kernel::DomainError;
use shared_kernel::calendar::national_holidays;
use uuid::Uuid;

use crate::enterprise::entities::absence::Absence;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::entities::work_schedule::WorkSchedule;
use crate::enterprise::value_objects::absence_kind::AbsenceKind;
use crate::enterprise::value_objects::month::{Month, months_text};

/// What one day expects; the default is a day with nothing to compare.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExpectedDay {
    pub minutes: Option<i64>,
    pub holiday: bool,
    /// The one that covers the day, with or without a schedule.
    pub absence: Option<(Uuid, AbsenceKind)>,
}

impl ExpectedDay {
    /// 0h00 that no holiday or absence explains, as on a Sunday, says no more than a day out of the
    /// employment.
    fn or_nothing(self) -> Self {
        if self.minutes == Some(0) && !self.holiday && self.absence.is_none() {
            Self::default()
        } else {
            self
        }
    }
}

/// The hours expected of an employee: his schedules, within his employment, less the days he was
/// free.
pub struct ExpectedHours<'a> {
    employee: &'a Employee,
    schedules: Vec<WorkSchedule>,
    absences: &'a [Absence],
}

impl<'a> ExpectedHours<'a> {
    pub fn new(
        employee: &'a Employee,
        mut schedules: Vec<WorkSchedule>,
        absences: &'a [Absence],
    ) -> Self {
        schedules.sort_by_key(WorkSchedule::starts_on);
        Self {
            employee,
            schedules,
            absences,
        }
    }

    /// One per day of the month.
    pub fn of_month(&self, month: Month) -> Vec<ExpectedDay> {
        let holidays = national_holidays(month.first_day().year()).unwrap_or_default();
        month.days().map(|date| self.on(date, &holidays)).collect()
    }

    pub fn of_day(&self, date: NaiveDate) -> ExpectedDay {
        self.on(date, &national_holidays(date.year()).unwrap_or_default())
    }

    /// Those of `months` that `other` expects differently.
    pub fn changed_months(&self, other: &ExpectedHours<'_>, months: &[Month]) -> Vec<Month> {
        months
            .iter()
            .copied()
            .filter(|month| self.of_month(*month) != other.of_month(*month))
            .collect()
    }

    fn on(&self, date: NaiveDate, holidays: &BTreeSet<NaiveDate>) -> ExpectedDay {
        if !self.employee.works_on(date) {
            return ExpectedDay::default();
        }
        let absence = self
            .absences
            .iter()
            .find(|absence| absence.covers(date))
            .map(|absence| (absence.id(), absence.kind()));
        let in_force = self
            .schedules
            .iter()
            .rev()
            .find(|schedule| schedule.starts_on() <= date)
            .filter(|schedule| !schedule.ends_the_hours());
        let Some(schedule) = in_force else {
            return ExpectedDay {
                absence,
                ..ExpectedDay::default()
            };
        };
        let holiday = holidays.contains(&date);
        let free = holiday || absence.is_some_and(|(_, kind)| kind.expects_nothing());
        let minutes = if free { 0 } else { schedule.minutes_on(date) };
        ExpectedDay {
            minutes: Some(minutes),
            holiday,
            absence,
        }
    }
}

fn the_months(months: &[Month]) -> &'static str {
    if months.len() == 1 {
        "o mês"
    } else {
        "os meses"
    }
}

/// A closed month keeps its sheet: refuses to remove the employee, and the dates of `after` when
/// one of the `closed` months would show something else than with the dates of `before`.
pub fn keep_closed_months(
    before: &Employee,
    after: &Employee,
    schedules: &[WorkSchedule],
    absences: &[Absence],
    closed: &[Month],
) -> Result<(), DomainError> {
    if after.is_removed() && !closed.is_empty() {
        return Err(DomainError::Rule {
            code: "employee_has_records",
            message: format!(
                "O ponto de {} deste funcionário está fechado. Use Desligar, ou peça ao dono para \
                 reabrir {}.",
                months_text(closed),
                the_months(closed)
            ),
        });
    }
    let before = ExpectedHours::new(before, schedules.to_vec(), absences);
    let after = ExpectedHours::new(after, schedules.to_vec(), absences);
    let shown = |hours: &ExpectedHours<'_>, month: Month| {
        hours
            .of_month(month)
            .into_iter()
            .map(ExpectedDay::or_nothing)
    };
    let changed: Vec<Month> = closed
        .iter()
        .copied()
        .filter(|month| shown(&before, *month).ne(shown(&after, *month)))
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    Err(DomainError::Rule {
        code: "month_closed",
        message: format!(
            "O ponto de {} já está fechado, e esta alteração mudaria o que ele mostra. Se ela \
             está certa, peça ao dono para reabrir {}.",
            months_text(&changed),
            the_months(&changed)
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::absence::NewAbsence;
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
        WorkSchedule::new(
            Uuid::nil(),
            Uuid::nil(),
            date(starts_on),
            minutes,
            chrono::DateTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    fn absence(kind: AbsenceKind, first: &str, last: &str) -> Absence {
        Absence::new(NewAbsence {
            company_id: Uuid::nil(),
            employee_id: Uuid::nil(),
            kind: Some(kind),
            starts_on: Some(date(first)),
            ends_on: Some(date(last)),
        })
        .unwrap()
    }

    fn of_month(
        employee: &Employee,
        schedules: Vec<WorkSchedule>,
        month: &str,
    ) -> Vec<ExpectedDay> {
        ExpectedHours::new(employee, schedules, &[]).of_month(Month::parse(month).unwrap())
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
    fn vacation_and_a_day_off_expect_nothing_and_the_two_absences_keep_the_hours() {
        let rita = employee("2024-03-01");
        for (kind, expected) in [
            (AbsenceKind::Vacation, [Some(0), Some(0)]),
            (AbsenceKind::DayOff, [Some(0), Some(0)]),
            (AbsenceKind::JustifiedAbsence, [Some(0), Some(480)]),
            (AbsenceKind::Absence, [Some(0), Some(480)]),
        ] {
            let absences = [absence(kind, "2026-10-12", "2026-10-13")];
            let covered = Some((absences[0].id(), kind));
            let month = Month::parse("2026-10").unwrap();

            let october =
                ExpectedHours::new(&rita, vec![schedule("2026-10-01", &FULL_WEEK)], &absences)
                    .of_month(month);
            let without_a_schedule =
                ExpectedHours::new(&rita, Vec::new(), &absences).of_month(month);

            assert_eq!([minutes(&october, 12), minutes(&october, 13)], expected);
            assert_eq!((october[10].absence, october[11].absence), (None, covered));
            assert_eq!((october[12].absence, october[13].absence), (covered, None));
            assert_eq!(
                without_a_schedule[12],
                ExpectedDay {
                    absence: covered,
                    ..ExpectedDay::default()
                }
            );
        }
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

    #[test]
    fn an_absence_covers_only_the_days_within_the_employment() {
        let mut rita = employee("2026-10-06");
        rita.change_termination(Some(date("2026-10-23")));
        let absences = [
            absence(AbsenceKind::DayOff, "2026-10-05", "2026-10-06"),
            absence(AbsenceKind::Vacation, "2026-10-19", "2026-10-30"),
        ];

        let october = ExpectedHours::new(&rita, Vec::new(), &absences)
            .of_month(Month::parse("2026-10").unwrap());

        let covered: Vec<usize> = (1..=31)
            .filter(|day| october[day - 1].absence.is_some())
            .collect();
        assert_eq!(covered, [6, 19, 20, 21, 22, 23]);
    }

    #[test]
    fn one_day_expects_what_it_expects_in_its_month() {
        let rita = employee("2026-10-06");
        let expected = ExpectedHours::new(&rita, vec![schedule("2026-01-01", &FULL_WEEK)], &[]);
        let october = Month::parse("2026-10").unwrap();

        let by_day: Vec<ExpectedDay> = october.days().map(|day| expected.of_day(day)).collect();

        assert_eq!(by_day, expected.of_month(october));
    }

    #[test]
    fn dates_that_change_a_closed_month_are_refused_and_only_those() {
        let months = ["2026-08", "2026-09", "2026-11"].map(|month| Month::parse(month).unwrap());
        let rita = employee("2024-03-01");
        let ending = |last_day: &str| {
            let mut rita = rita.clone();
            rita.change_termination(Some(date(last_day)));
            rita
        };
        let admitted = |first_day: &str| {
            let mut rita = rita.clone();
            rita.change_admission(date(first_day));
            rita
        };
        let schedules = [
            schedule("2026-08-10", &FULL_WEEK),
            schedule("2026-11-01", &[0; 7]),
        ];
        let refused =
            |after: &Employee| match keep_closed_months(&rita, after, &schedules, &[], &months) {
                Err(DomainError::Rule { code, message }) => {
                    assert_eq!(code, "month_closed");
                    Some(message)
                }
                Err(other) => panic!("{other:?}"),
                Ok(()) => None,
            };

        assert_eq!(
            refused(&ending("2026-09-20")).as_deref(),
            Some(
                "O ponto de 09/2026 já está fechado, e esta alteração mudaria o que ele mostra. \
                 Se ela está certa, peça ao dono para reabrir o mês."
            )
        );
        assert_eq!(
            refused(&ending("2026-08-14")).as_deref(),
            Some(
                "O ponto de 08/2026 e 09/2026 já está fechado, e esta alteração mudaria o que ele \
                 mostra. Se ela está certa, peça ao dono para reabrir os meses."
            )
        );
        assert!(refused(&ending("2026-08-31")).unwrap().contains("09/2026"));
        assert!(
            refused(&admitted("2026-08-11"))
                .unwrap()
                .contains("08/2026")
        );
        for (after, why) in [
            (ending("2026-09-30"), "every day of the closed months stays"),
            (ending("2026-10-15"), "October is open"),
            (
                admitted("2026-08-10"),
                "nothing was expected before the schedule",
            ),
            (
                admitted("2023-01-01"),
                "an earlier admission expects nothing more",
            ),
        ] {
            assert_eq!(refused(&after), None, "{why}");
        }
        let undone = keep_closed_months(&ending("2026-09-20"), &rita, &schedules, &[], &months);
        assert!(undone.is_err());
        let vacation = [absence(AbsenceKind::Vacation, "2026-09-14", "2026-09-25")];
        for (last_day, absences, accepted) in [
            ("2026-09-20", &[][..], true),
            ("2026-09-20", &vacation[..], false),
            ("2026-09-25", &vacation[..], true),
        ] {
            let kept = keep_closed_months(&rita, &ending(last_day), &[], absences, &months);

            assert_eq!(kept.is_ok(), accepted, "{last_day}");
        }
    }

    #[test]
    fn a_weekend_at_zero_says_no_more_than_a_day_out_of_the_employment() {
        let schedules = [schedule("2026-10-01", &[480, 480, 480, 480, 480, 0, 0])];
        let joao = employee("2026-10-01");
        let ended = |last_day: &str| {
            let mut joao = joao.clone();
            joao.change_termination(Some(date(last_day)));
            joao
        };
        let day_off = [absence(AbsenceKind::DayOff, "2027-01-30", "2027-01-30")];
        for (before, after, absences, closed, accepted) in [
            (&joao, &ended("2027-01-29"), &[][..], "2027-01", true),
            (&ended("2027-01-29"), &joao, &[][..], "2027-01", true),
            (&joao, &ended("2027-01-28"), &[][..], "2027-01", false),
            (&joao, &ended("2027-01-29"), &day_off[..], "2027-01", false),
            (
                &employee("2027-08-01"),
                &employee("2027-08-02"),
                &[][..],
                "2027-08",
                true,
            ),
            (
                &employee("2027-05-01"),
                &employee("2027-05-03"),
                &[][..],
                "2027-05",
                false,
            ),
        ] {
            let closed = [Month::parse(closed).unwrap()];

            let kept = keep_closed_months(before, after, &schedules, absences, &closed);

            assert_eq!(
                kept.is_ok(),
                accepted,
                "{:?} to {:?}",
                (before.admitted_on(), before.terminated_on()),
                (after.admitted_on(), after.terminated_on())
            );
        }
    }

    #[test]
    fn an_employee_with_a_closed_month_is_not_removed() {
        let months = ["2026-09", "2026-08"].map(|month| Month::parse(month).unwrap());
        let rita = employee("2024-03-01");
        let mut removed = rita.clone();
        removed.remove();

        let refused = keep_closed_months(&rita, &removed, &[], &[], &months);

        assert!(matches!(
            refused,
            Err(DomainError::Rule { code: "employee_has_records", message })
                if message.contains("08/2026 e 09/2026") && message.ends_with("reabrir os meses.")
        ));
        assert!(keep_closed_months(&rita, &removed, &[], &[], &[]).is_ok());
    }
}
