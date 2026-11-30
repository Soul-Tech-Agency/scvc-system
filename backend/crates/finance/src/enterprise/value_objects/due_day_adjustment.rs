use chrono::{Datelike, NaiveDate};
use shared_kernel::calendar::{BusinessWeek, banking_holidays, is_business_day};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DueDayAdjustment {
    None,
    #[default]
    PreviousBusinessDay,
}

text_enum!(DueDayAdjustment, "due_day_adjustment", "Escolha como ajustar o vencimento em dia sem expediente.", {
    None => "none",
    PreviousBusinessDay => "previous_business_day",
});

pub fn is_banking_day(date: NaiveDate) -> bool {
    banking_holidays(date.year())
        .is_some_and(|holidays| is_business_day(date, BusinessWeek::MondayToFriday, &holidays))
}

impl DueDayAdjustment {
    pub fn apply(self, date: NaiveDate, earliest: NaiveDate) -> NaiveDate {
        if self == Self::None || is_banking_day(date) {
            return date;
        }
        let mut previous = date;
        while let Some(day) = previous.pred_opt() {
            if day < earliest {
                break;
            }
            if is_banking_day(day) {
                return day;
            }
            previous = day;
        }
        let mut next = date;
        while let Some(day) = next.succ_opt() {
            if is_banking_day(day) {
                return day;
            }
            if day.year() > date.year() + 1 {
                break;
            }
            next = day;
        }
        date
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(DueDayAdjustment);

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn the_default_adjustment_is_the_previous_business_day() {
        assert_eq!(
            DueDayAdjustment::default(),
            DueDayAdjustment::PreviousBusinessDay
        );
    }

    #[test]
    fn none_keeps_a_day_without_bank_service() {
        assert_eq!(
            DueDayAdjustment::None.apply(date("2026-12-20"), date("2026-12-01")),
            date("2026-12-20")
        );
    }

    #[test]
    fn a_business_day_never_moves() {
        assert_eq!(
            DueDayAdjustment::PreviousBusinessDay.apply(date("2027-01-20"), date("2027-01-01")),
            date("2027-01-20")
        );
    }

    #[test]
    fn a_day_without_bank_service_moves_to_the_previous_business_day_inside_the_month() {
        let previous = DueDayAdjustment::PreviousBusinessDay;
        assert_eq!(
            previous.apply(date("2026-12-20"), date("2026-12-01")),
            date("2026-12-18")
        );
        assert_eq!(
            previous.apply(date("2026-11-20"), date("2026-11-01")),
            date("2026-11-19")
        );
        assert_eq!(
            previous.apply(date("2027-01-01"), date("2027-01-01")),
            date("2027-01-04")
        );
    }

    #[test]
    fn a_text_other_than_the_two_settings_is_refused_with_the_field_and_message() {
        for text in ["", "next_business_day", "None", "previous", " none"] {
            assert!(
                matches!(
                    text.parse::<DueDayAdjustment>(),
                    Err(shared_kernel::DomainError::Invalid {
                        field: "due_day_adjustment",
                        ..
                    })
                ),
                "{text:?}"
            );
        }
        assert_eq!(
            "none".parse::<DueDayAdjustment>().unwrap(),
            DueDayAdjustment::None
        );
        assert_eq!(
            "previous_business_day".parse::<DueDayAdjustment>().unwrap(),
            DueDayAdjustment::PreviousBusinessDay
        );
    }

    #[test]
    fn a_weekend_inside_the_earliest_day_goes_forward_never_before_it() {
        let previous = DueDayAdjustment::PreviousBusinessDay;
        assert_eq!(
            previous.apply(date("2027-01-02"), date("2027-01-01")),
            date("2027-01-04")
        );
        assert_eq!(
            previous.apply(date("2026-08-01"), date("2026-08-01")),
            date("2026-08-03")
        );
    }

    #[test]
    fn a_banking_day_needs_a_weekday_that_is_no_banking_holiday() {
        assert!(is_banking_day(date("2026-12-18")));
        assert!(!is_banking_day(date("2026-12-19")));
        assert!(!is_banking_day(date("2027-02-08")));
        assert!(!is_banking_day(date("2027-02-09")));
        assert!(!is_banking_day(date("2027-05-27")));
        assert!(is_banking_day(date("2026-12-31")));
        assert!(is_banking_day(date("2023-11-20")));
        assert!(!is_banking_day(date("2024-11-20")));
    }
}
