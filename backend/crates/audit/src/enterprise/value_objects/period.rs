use chrono::{DateTime, Utc};
use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Period {
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
}

impl Period {
    pub fn new(
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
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

    pub fn from(&self) -> Option<DateTime<Utc>> {
        self.from
    }

    pub fn to(&self) -> Option<DateTime<Utc>> {
        self.to
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    #[test]
    fn both_ends_are_optional() {
        let start = at("2026-10-01T00:00:00-03:00");

        assert_eq!(
            (Period::default().from(), Period::default().to()),
            (None, None)
        );
        assert_eq!(Period::new(Some(start), None).unwrap().from(), Some(start));
        assert_eq!(Period::new(None, Some(start)).unwrap().to(), Some(start));
    }

    #[test]
    fn keeps_the_instants_whatever_offset_they_came_with() {
        let period = Period::new(
            Some(at("2026-10-01T00:00:00-03:00")),
            Some(at("2026-10-01T23:59:59-03:00")),
        )
        .unwrap();

        assert_eq!(period.from(), Some(at("2026-10-01T03:00:00Z")));
        assert_eq!(period.to(), Some(at("2026-10-02T02:59:59Z")));
    }

    #[test]
    fn an_end_before_the_start_is_invalid_on_to() {
        let error = Period::new(
            Some(at("2026-10-02T00:00:00Z")),
            Some(at("2026-10-01T23:59:59Z")),
        )
        .unwrap_err();

        assert!(matches!(error, DomainError::Invalid { field: "to", .. }));
        assert_eq!(
            error.to_string(),
            "invalid to: O fim do período deve ser igual ou posterior ao início."
        );
    }

    #[test]
    fn a_single_instant_is_a_valid_period() {
        let instant = at("2026-10-01T12:00:00Z");

        assert!(Period::new(Some(instant), Some(instant)).is_ok());
    }
}
