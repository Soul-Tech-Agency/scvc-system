use chrono::NaiveDate;
use shared_kernel::calendar::{BusinessWeek, national_holidays, nth_business_day};

pub fn fifth_business_day(year: i32, month: u32) -> Option<NaiveDate> {
    nth_business_day(
        year,
        month,
        5,
        BusinessWeek::MondayToSaturday,
        &national_holidays(year)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_monday_to_saturday_without_national_holidays() {
        assert_eq!(fifth_business_day(2026, 11), "2026-11-07".parse().ok());
        assert_eq!(fifth_business_day(2026, 12), "2026-12-05".parse().ok());
        assert_eq!(fifth_business_day(2027, 4), "2027-04-06".parse().ok());
        assert_eq!(fifth_business_day(2026, 13), None);
    }
}
