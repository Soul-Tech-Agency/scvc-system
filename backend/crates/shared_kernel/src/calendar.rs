//! Pure business-day calendar (no I/O). See `docs/calendar.md`.

use std::collections::BTreeSet;

use chrono::{Datelike, Duration, NaiveDate, Weekday};

/// Fixed federal holidays as (month, day).
const FIXED_NATIONAL_HOLIDAYS: [(u32, u32); 9] = [
    (1, 1),
    (4, 21),
    (5, 1),
    (9, 7),
    (10, 12),
    (11, 2),
    (11, 15),
    (11, 20),
    (12, 25),
];

/// Offsets from Easter Sunday: Carnival Monday and Tuesday, Corpus Christi.
const BANKING_EASTER_OFFSETS: [i64; 3] = [-48, -47, 60];
const GOOD_FRIDAY_OFFSET: i64 = -2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusinessWeek {
    MondayToSaturday,
    MondayToFriday,
}

impl BusinessWeek {
    fn works_on(self, weekday: Weekday) -> bool {
        match self {
            Self::MondayToSaturday => weekday != Weekday::Sun,
            Self::MondayToFriday => !matches!(weekday, Weekday::Sat | Weekday::Sun),
        }
    }
}

/// First and last year the calendar supports (Gregorian, four-digit).
pub const SUPPORTED_YEARS: std::ops::RangeInclusive<i32> = 1583..=9999;

/// 20/11 became a national holiday with Lei 14.759/2023, from 2024.
const BLACK_CONSCIOUSNESS_FIRST_YEAR: i32 = 2024;

/// Gregorian Easter Sunday (Meeus/Jones/Butcher); `None` outside `SUPPORTED_YEARS`.
pub fn easter_sunday(year: i32) -> Option<NaiveDate> {
    if !SUPPORTED_YEARS.contains(&year) {
        return None;
    }
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32)
}

/// Federal holidays of a year: the fixed list (including 20/11, Lei 14.759/2023)
/// and Sexta-feira Santa. 20/11 only from 2024. Carnival and Corpus Christi are
/// not included. `None` outside `SUPPORTED_YEARS`.
pub fn national_holidays(year: i32) -> Option<BTreeSet<NaiveDate>> {
    let easter = easter_sunday(year)?;
    let mut set: BTreeSet<NaiveDate> = FIXED_NATIONAL_HOLIDAYS
        .iter()
        .filter(|&&(month, day)| (month, day) != (11, 20) || year >= BLACK_CONSCIOUSNESS_FIRST_YEAR)
        .filter_map(|&(month, day)| NaiveDate::from_ymd_opt(year, month, day))
        .collect();
    set.insert(easter + Duration::days(GOOD_FRIDAY_OFFSET));
    Some(set)
}

/// National holidays plus Carnival Monday and Tuesday and Corpus Christi.
pub fn banking_holidays(year: i32) -> Option<BTreeSet<NaiveDate>> {
    let mut set = national_holidays(year)?;
    let easter = easter_sunday(year)?;
    set.extend(
        BANKING_EASTER_OFFSETS
            .iter()
            .map(|&offset| easter + Duration::days(offset)),
    );
    Some(set)
}

pub fn is_business_day(
    date: NaiveDate,
    week: BusinessWeek,
    holidays: &BTreeSet<NaiveDate>,
) -> bool {
    week.works_on(date.weekday()) && !holidays.contains(&date)
}

/// The `n`th (1-based) business day of the month; `None` when `n` is zero, the
/// month is invalid, the month has fewer business days, or `holidays` holds a
/// date of another year (pass the set of the month's own year).
pub fn nth_business_day(
    year: i32,
    month: u32,
    n: u32,
    week: BusinessWeek,
    holidays: &BTreeSet<NaiveDate>,
) -> Option<NaiveDate> {
    if n == 0 || holidays.iter().any(|holiday| holiday.year() != year) {
        return None;
    }
    let mut day = NaiveDate::from_ymd_opt(year, month, 1)?;
    let mut count = 0;
    while day.month() == month {
        if is_business_day(day, week, holidays) {
            count += 1;
            if count == n {
                return Some(day);
            }
        }
        day = day.succ_opt()?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn dates(list: &[&str]) -> BTreeSet<NaiveDate> {
        list.iter().map(|text| date(text)).collect()
    }

    #[test]
    fn computes_easter_sunday() {
        for (year, easter) in [
            (2000, "2000-04-23"),
            (2024, "2024-03-31"),
            (2025, "2025-04-20"),
            (2026, "2026-04-05"),
            (2027, "2027-03-28"),
            (2028, "2028-04-16"),
            (2029, "2029-04-01"),
            (2030, "2030-04-21"),
            (2038, "2038-04-25"),
        ] {
            assert_eq!(easter_sunday(year), Some(date(easter)), "{year}");
        }
    }

    #[test]
    fn national_holidays_per_year() {
        let cases = [
            (2025, "2025-04-18"),
            (2026, "2026-04-03"),
            (2027, "2027-03-26"),
            (2028, "2028-04-14"),
            (2029, "2029-03-30"),
            (2030, "2030-04-19"),
        ];
        for (year, good_friday) in cases {
            let fixed = [
                "01-01", "04-21", "05-01", "09-07", "10-12", "11-02", "11-15", "11-20", "12-25",
            ];
            let mut expected: Vec<String> = fixed.iter().map(|d| format!("{year}-{d}")).collect();
            expected.push(good_friday.to_string());
            let expected: BTreeSet<NaiveDate> = expected.iter().map(|d| date(d)).collect();
            assert_eq!(national_holidays(year).unwrap(), expected, "{year}");
            assert_eq!(expected.len(), 10);
        }
    }

    #[test]
    fn carnival_and_corpus_christi_are_not_national_holidays() {
        let holidays = national_holidays(2025).unwrap();
        for day in ["2025-03-03", "2025-03-04", "2025-06-19"] {
            assert!(!holidays.contains(&date(day)), "{day}");
        }
    }

    #[test]
    fn banking_holidays_add_carnival_and_corpus_christi() {
        let banking = banking_holidays(2025).unwrap();
        let national = national_holidays(2025).unwrap();
        let extra: BTreeSet<NaiveDate> = banking.difference(&national).copied().collect();
        assert_eq!(extra, dates(&["2025-03-03", "2025-03-04", "2025-06-19"]));
        let extra_2026: BTreeSet<NaiveDate> = banking_holidays(2026)
            .unwrap()
            .difference(&national_holidays(2026).unwrap())
            .copied()
            .collect();
        assert_eq!(
            extra_2026,
            dates(&["2026-02-16", "2026-02-17", "2026-06-04"])
        );
    }

    #[test]
    fn weekdays_follow_the_chosen_week() {
        let none = BTreeSet::new();
        let saturday = date("2026-11-07");
        let sunday = date("2026-11-08");
        assert!(is_business_day(
            saturday,
            BusinessWeek::MondayToSaturday,
            &none
        ));
        assert!(!is_business_day(
            saturday,
            BusinessWeek::MondayToFriday,
            &none
        ));
        assert!(!is_business_day(
            sunday,
            BusinessWeek::MondayToSaturday,
            &none
        ));
        assert!(!is_business_day(
            sunday,
            BusinessWeek::MondayToFriday,
            &none
        ));
    }

    #[test]
    fn a_holiday_is_not_a_business_day() {
        let holidays = national_holidays(2026).unwrap();
        assert!(!is_business_day(
            date("2026-11-02"),
            BusinessWeek::MondayToSaturday,
            &holidays
        ));
        assert!(!is_business_day(
            date("2026-04-03"),
            BusinessWeek::MondayToSaturday,
            &holidays
        ));
        assert!(is_business_day(
            date("2026-02-16"),
            BusinessWeek::MondayToSaturday,
            &holidays
        ));
    }

    #[test]
    fn fifth_business_day_examples_from_the_spec() {
        let week = BusinessWeek::MondayToSaturday;
        // November 2026: 01 is Sunday, 02 is Finados.
        assert_eq!(
            nth_business_day(2026, 11, 5, week, &national_holidays(2026).unwrap()),
            Some(date("2026-11-07"))
        );
        // December 2026: 01 Tue ... 05 Sat.
        assert_eq!(
            nth_business_day(2026, 12, 5, week, &national_holidays(2026).unwrap()),
            Some(date("2026-12-05"))
        );
        // March 2025: Carnival (03-04) counts as business days.
        assert_eq!(
            nth_business_day(2025, 3, 5, week, &national_holidays(2025).unwrap()),
            Some(date("2025-03-06"))
        );
        // January 2026: 01 holiday, 02 Fri, 03 Sat, 04 Sun, 05 Mon, 06 Tue, 07 Wed.
        assert_eq!(
            nth_business_day(2026, 1, 5, week, &national_holidays(2026).unwrap()),
            Some(date("2026-01-07"))
        );
    }

    #[test]
    fn fifth_business_day_with_good_friday_and_monday_to_friday() {
        let holidays = national_holidays(2026).unwrap();
        // April 2026: 01 Wed, 02 Thu, 03 Good Friday, 04 Sat, 05 Sun, 06 Mon, 07 Tue, 08 Wed.
        assert_eq!(
            nth_business_day(2026, 4, 5, BusinessWeek::MondayToSaturday, &holidays),
            Some(date("2026-04-07"))
        );
        assert_eq!(
            nth_business_day(2026, 4, 5, BusinessWeek::MondayToFriday, &holidays),
            Some(date("2026-04-08"))
        );
    }

    #[test]
    fn nth_business_day_edges() {
        let none = BTreeSet::new();
        let week = BusinessWeek::MondayToSaturday;
        assert_eq!(nth_business_day(2026, 11, 0, week, &none), None);
        assert_eq!(nth_business_day(2026, 13, 1, week, &none), None);
        assert_eq!(nth_business_day(2026, 2, 40, week, &none), None);
        assert_eq!(
            nth_business_day(2026, 2, 24, week, &none),
            Some(date("2026-02-28"))
        );
        assert_eq!(nth_business_day(2026, 2, 25, week, &none), None);
    }

    #[test]
    fn easter_and_holidays_are_none_outside_the_supported_years() {
        for year in [0, 1582, 10_000, -5] {
            assert_eq!(easter_sunday(year), None, "{year}");
            assert_eq!(national_holidays(year), None, "{year}");
            assert_eq!(banking_holidays(year), None, "{year}");
        }
        assert!(easter_sunday(1583).is_some());
        assert!(easter_sunday(9999).is_some());
    }

    #[test]
    fn the_20th_of_november_is_a_holiday_only_from_2024() {
        assert!(
            !national_holidays(2023)
                .unwrap()
                .contains(&date("2023-11-20"))
        );
        assert_eq!(national_holidays(2023).unwrap().len(), 9);
        assert!(
            national_holidays(2024)
                .unwrap()
                .contains(&date("2024-11-20"))
        );
        assert!(
            !banking_holidays(2023)
                .unwrap()
                .contains(&date("2023-11-20"))
        );
        assert!(
            banking_holidays(2024)
                .unwrap()
                .contains(&date("2024-11-20"))
        );
    }

    #[test]
    fn nth_business_day_refuses_a_holiday_set_of_another_year() {
        let week = BusinessWeek::MondayToSaturday;
        let other_year = national_holidays(2025).unwrap();
        assert_eq!(nth_business_day(2026, 11, 5, week, &other_year), None);
        let own_year = national_holidays(2026).unwrap();
        assert!(nth_business_day(2026, 11, 5, week, &own_year).is_some());
    }
}
