use chrono::NaiveDate;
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

    #[test]
    fn an_open_period_contains_everything() {
        assert!(DatePeriod::default().contains(date("1990-01-01")));
    }
}
