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

    #[cfg(test)]
    pub fn contains(&self, moment: DateTime<Utc>) -> bool {
        self.from.is_none_or(|from| moment >= from) && self.to.is_none_or(|to| moment <= to)
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn both_ends_are_included() {
        let now = Utc::now();
        let period = Period::new(Some(now), Some(now)).unwrap();

        assert!(period.contains(now));
        assert!(!period.contains(now + Duration::seconds(1)));
    }

    #[test]
    fn rejects_an_end_before_the_start() {
        let now = Utc::now();

        assert!(matches!(
            Period::new(Some(now), Some(now - Duration::seconds(1))),
            Err(DomainError::Invalid { field: "to", .. })
        ));
    }

    #[test]
    fn an_open_period_contains_everything() {
        assert!(Period::default().contains(Utc::now()));
    }
}
