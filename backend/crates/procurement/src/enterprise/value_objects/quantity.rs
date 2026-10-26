use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use shared_kernel::DomainError;

const MAX_PLACES: u32 = 3;
const LIMIT: i64 = 1_000_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quantity(Decimal);

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "quantity",
        message: message.to_string(),
    }
}

impl Quantity {
    pub fn new(value: Decimal) -> Result<Self, DomainError> {
        if value <= Decimal::ZERO {
            return Err(invalid("Informe uma quantidade maior que zero."));
        }
        let value = value.normalize();
        if value.scale() > MAX_PLACES {
            return Err(invalid("Use no máximo 3 casas decimais."));
        }
        if value >= Decimal::from(LIMIT) {
            return Err(invalid("A quantidade deve ser menor que 1 trilhão."));
        }
        Ok(Self(value))
    }

    pub fn value(self) -> Decimal {
        self.0
    }

    pub fn total(self, unit_price: i64) -> Option<i64> {
        Decimal::from(unit_price)
            .checked_mul(self.0)?
            .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
            .to_i64()
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn quantity(text: &str) -> Result<Quantity, DomainError> {
        Quantity::new(Decimal::from_str(text).unwrap())
    }

    fn message(result: Result<Quantity, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid {
                field: "quantity",
                message,
            }) => message,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn a_quantity_of_zero_or_less_is_invalid() {
        assert_eq!(
            message(quantity("0")),
            "Informe uma quantidade maior que zero."
        );
        assert_eq!(
            message(quantity("-1")),
            "Informe uma quantidade maior que zero."
        );
    }

    #[test]
    fn more_than_three_decimal_places_is_invalid() {
        assert_eq!(
            message(quantity("2.5555")),
            "Use no máximo 3 casas decimais."
        );
    }

    #[test]
    fn trailing_zeros_are_not_decimal_places() {
        assert_eq!(quantity("2.5000").unwrap().value().to_string(), "2.5");
        assert_eq!(quantity("10.000").unwrap().value().to_string(), "10");
    }

    #[test]
    fn a_quantity_that_does_not_fit_the_column_is_invalid() {
        assert!(quantity("999999999999.999").is_ok());
        assert!(quantity("1000000000000").is_err());
    }

    #[test]
    fn the_total_is_rounded_half_up_to_the_cent() {
        assert_eq!(quantity("2.5").unwrap().total(3_333), Some(8_333));
        assert_eq!(quantity("10").unwrap().total(4_300), Some(43_000));
        assert_eq!(quantity("0.5").unwrap().total(1), Some(1));
        assert_eq!(quantity("0.001").unwrap().total(1), Some(0));
    }

    #[test]
    fn a_total_that_does_not_fit_in_cents_is_none() {
        assert_eq!(quantity("999999999999").unwrap().total(i64::MAX), None);
        assert_eq!(
            quantity("999999999999.999").unwrap().total(19_999_999_998),
            None
        );
        assert_eq!(quantity("461168602").unwrap().total(20_000_000_000), None);
        assert_eq!(
            quantity("461168601").unwrap().total(20_000_000_000),
            Some(9_223_372_020_000_000_000)
        );
    }
}
