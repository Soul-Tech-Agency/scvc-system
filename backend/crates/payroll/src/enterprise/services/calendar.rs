use chrono::{Datelike, NaiveDate, Weekday};

/// Stand-in for `shared_kernel::calendar` (#74, ADR 0015): weekdays only, without holidays.
/// Replace with the kernel calendar when #74 is integrated.
pub fn fifth_business_day(year: i32, month: u32) -> Option<NaiveDate> {
    let mut day = NaiveDate::from_ymd_opt(year, month, 1)?;
    let mut counted = 0;
    loop {
        if !matches!(day.weekday(), Weekday::Sat | Weekday::Sun) {
            counted += 1;
            if counted == 5 {
                return Some(day);
            }
        }
        day = day.succ_opt()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_weekdays_from_the_first_of_the_month() {
        assert_eq!(fifth_business_day(2026, 11), "2026-11-06".parse().ok());
        assert_eq!(fifth_business_day(2026, 12), "2026-12-07".parse().ok());
        assert_eq!(fifth_business_day(2026, 13), None);
    }
}
