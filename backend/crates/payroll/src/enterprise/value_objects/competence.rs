use chrono::{Datelike, Months, NaiveDate};
use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Competence(NaiveDate);

impl Competence {
    pub fn new(field: &'static str, date: NaiveDate) -> Result<Self, DomainError> {
        if date.day() != 1 {
            return Err(DomainError::Invalid {
                field,
                message: "A competência é o primeiro dia do mês.".to_string(),
            });
        }
        Ok(Self(date))
    }

    pub fn of(year: i32, month: u32) -> Result<Self, DomainError> {
        NaiveDate::from_ymd_opt(year, month, 1)
            .map(Self)
            .ok_or_else(|| DomainError::Invalid {
                field: "competence",
                message: "Competência inválida.".to_string(),
            })
    }

    pub fn first_day(&self) -> NaiveDate {
        self.0
    }

    pub fn previous_day(&self) -> Option<NaiveDate> {
        self.0.pred_opt()
    }

    pub fn next(&self) -> Option<Self> {
        self.0.checked_add_months(Months::new(1)).map(Self)
    }

    pub fn last_day(&self) -> Option<NaiveDate> {
        self.next().and_then(|next| next.previous_day())
    }

    pub fn months_before(&self, months: u32) -> Option<Self> {
        self.0.checked_sub_months(Months::new(months)).map(Self)
    }
}

impl std::fmt::Display for Competence {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:02}/{}", self.0.month(), self.0.year())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(value: &str) -> NaiveDate {
        value.parse().unwrap()
    }

    #[test]
    fn a_competence_is_the_first_day_of_a_month() {
        assert_eq!(
            Competence::new("competence", date("2026-10-01"))
                .unwrap()
                .first_day(),
            date("2026-10-01")
        );
        assert!(matches!(
            Competence::new("valid_from", date("2026-10-02")),
            Err(DomainError::Invalid {
                field: "valid_from",
                ..
            })
        ));
    }

    #[test]
    fn displays_as_month_and_year() {
        assert_eq!(Competence::of(2026, 10).unwrap().to_string(), "10/2026");
        assert!(Competence::of(2026, 13).is_err());
    }

    #[test]
    fn steps_back_by_months_and_days() {
        let october = Competence::of(2026, 10).unwrap();

        assert_eq!(october.months_before(11), Competence::of(2025, 11).ok());
        assert_eq!(october.previous_day(), Some(date("2026-09-30")));
    }
}
