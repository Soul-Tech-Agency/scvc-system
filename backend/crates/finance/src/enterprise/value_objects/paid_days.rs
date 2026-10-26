use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use shared_kernel::DomainError;

const MAX_HALF_DAYS: i16 = 62;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaidDays(i16);

pub fn invalid_days() -> DomainError {
    DomainError::Invalid {
        field: "days",
        message: "Informe os dias pagos, em dias ou meios dias, só para Diária.".to_string(),
    }
}

impl PaidDays {
    pub fn from_days(days: Decimal) -> Result<Self, DomainError> {
        let halves = days.checked_mul(Decimal::TWO).ok_or_else(invalid_days)?;
        if !halves.fract().is_zero() {
            return Err(invalid_days());
        }
        Self::from_half_days(halves.to_i16().ok_or_else(invalid_days)?)
    }

    pub fn from_half_days(half_days: i16) -> Result<Self, DomainError> {
        if !(1..=MAX_HALF_DAYS).contains(&half_days) {
            return Err(invalid_days());
        }
        Ok(Self(half_days))
    }

    pub fn half_days(&self) -> i16 {
        self.0
    }

    pub fn days(&self) -> Decimal {
        days_of(i64::from(self.0))
    }

    pub fn describe(&self) -> String {
        let unit = if self.0 <= 2 { "dia" } else { "dias" };
        format!("{} {unit}", decimal_comma(self.days()))
    }
}

pub fn days_of(half_days: i64) -> Decimal {
    Decimal::new(half_days * 5, 1).normalize()
}

fn decimal_comma(value: Decimal) -> String {
    value.normalize().to_string().replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(text: &str) -> Result<PaidDays, DomainError> {
        PaidDays::from_days(text.parse().unwrap())
    }

    #[test]
    fn keeps_whole_and_half_days_as_half_days() {
        assert_eq!(days("4.5").unwrap().half_days(), 9);
        assert_eq!(days("5").unwrap().half_days(), 10);
        assert_eq!(days("0.5").unwrap().half_days(), 1);
        assert_eq!(days("31").unwrap().half_days(), 62);
    }

    #[test]
    fn rejects_days_not_in_halves_or_outside_half_a_day_to_thirty_one() {
        for text in ["4.3", "0", "-1", "31.5", "0.25", "100000"] {
            assert!(
                matches!(days(text), Err(DomainError::Invalid { field: "days", .. })),
                "{text}"
            );
        }
        assert!(PaidDays::from_half_days(0).is_err());
        assert!(PaidDays::from_half_days(63).is_err());
    }

    #[test]
    fn a_number_of_days_too_large_to_double_is_invalid() {
        assert!(matches!(
            PaidDays::from_days(Decimal::MAX),
            Err(DomainError::Invalid { field: "days", .. })
        ));
    }

    #[test]
    fn gives_the_days_back_as_a_decimal() {
        assert_eq!(
            days("4.5").unwrap().days(),
            "4.5".parse::<Decimal>().unwrap()
        );
        assert_eq!(days("5").unwrap().days().to_string(), "5");
    }

    #[test]
    fn describes_one_day_or_less_in_the_singular() {
        assert_eq!(days("4.5").unwrap().describe(), "4,5 dias");
        assert_eq!(days("1").unwrap().describe(), "1 dia");
        assert_eq!(days("0.5").unwrap().describe(), "0,5 dia");
        assert_eq!(days("1.5").unwrap().describe(), "1,5 dias");
    }
}
