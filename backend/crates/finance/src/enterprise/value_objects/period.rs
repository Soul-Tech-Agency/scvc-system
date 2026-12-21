use chrono::{Datelike, NaiveDate};
use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DatePeriod {
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

impl DatePeriod {
    pub fn new(from: Option<NaiveDate>, to: Option<NaiveDate>) -> Result<Self, DomainError> {
        if let (Some(from), Some(to)) = (from, to)
            && to < from
        {
            return Err(DomainError::Invalid {
                field: "to",
                message: "O fim do período deve ser igual ou posterior ao início.".to_string(),
            });
        }
        Ok(Self { from, to })
    }

    pub fn from(&self) -> Option<NaiveDate> {
        self.from
    }

    pub fn to(&self) -> Option<NaiveDate> {
        self.to
    }

    pub fn covers_whole_months(&self, today: NaiveDate) -> bool {
        match (self.from, self.to) {
            (Some(from), Some(to)) => {
                from.day() == 1 && to.succ_opt().is_some_and(|next| next.day() == 1) && to < today
            }
            _ => false,
        }
    }

    #[cfg(test)]
    pub fn contains(&self, date: NaiveDate) -> bool {
        self.from.is_none_or(|from| date >= from) && self.to.is_none_or(|to| date <= to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn both_ends_are_included() {
        let period = DatePeriod::new(Some(date("2026-03-01")), Some(date("2026-03-31"))).unwrap();

        assert!(period.contains(date("2026-03-01")));
        assert!(period.contains(date("2026-03-31")));
        assert!(!period.contains(date("2026-04-01")));
    }

    #[test]
    fn rejects_an_end_before_the_start() {
        assert!(matches!(
            DatePeriod::new(Some(date("2026-03-02")), Some(date("2026-03-01"))),
            Err(DomainError::Invalid { field: "to", .. })
        ));
    }

    fn period(from: Option<&str>, to: Option<&str>) -> DatePeriod {
        DatePeriod::new(from.map(date), to.map(date)).unwrap()
    }

    const TODAY: &str = "2026-12-13";

    #[test]
    fn a_single_whole_month_covers_whole_months() {
        assert!(period(Some("2026-02-01"), Some("2026-02-28")).covers_whole_months(date(TODAY)));
    }

    #[test]
    fn several_whole_months_cover_whole_months() {
        assert!(period(Some("2026-01-01"), Some("2026-11-30")).covers_whole_months(date(TODAY)));
    }

    #[test]
    fn a_partial_start_does_not_cover_whole_months() {
        assert!(!period(Some("2026-01-02"), Some("2026-03-31")).covers_whole_months(date(TODAY)));
    }

    #[test]
    fn a_partial_end_does_not_cover_whole_months() {
        assert!(!period(Some("2026-01-01"), Some("2026-03-30")).covers_whole_months(date(TODAY)));
    }

    #[test]
    fn a_single_day_does_not_cover_whole_months() {
        assert!(!period(Some("2026-03-10"), Some("2026-03-10")).covers_whole_months(date(TODAY)));
    }

    #[test]
    fn the_incomplete_current_month_does_not_cover_whole_months() {
        assert!(!period(Some("2026-12-01"), Some("2026-12-31")).covers_whole_months(date(TODAY)));
        assert!(!period(Some("2026-11-01"), Some("2026-12-31")).covers_whole_months(date(TODAY)));
    }

    #[test]
    fn a_month_ending_today_does_not_cover_whole_months() {
        assert!(
            !period(Some("2026-11-01"), Some("2026-11-30")).covers_whole_months(date("2026-11-30"))
        );
    }

    #[test]
    fn a_month_ended_yesterday_covers_whole_months() {
        assert!(
            period(Some("2026-11-01"), Some("2026-11-30")).covers_whole_months(date("2026-12-01"))
        );
    }

    #[test]
    fn an_open_ended_period_does_not_cover_whole_months() {
        assert!(!period(Some("2026-01-01"), None).covers_whole_months(date(TODAY)));
        assert!(!period(None, Some("2026-01-31")).covers_whole_months(date(TODAY)));
        assert!(!DatePeriod::default().covers_whole_months(date(TODAY)));
    }

    #[test]
    fn an_open_period_contains_everything() {
        assert!(DatePeriod::default().contains(date("1990-01-01")));
    }
}
