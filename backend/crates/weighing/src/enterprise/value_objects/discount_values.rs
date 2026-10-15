use rust_decimal::Decimal;
use shared_kernel::DomainError;

const MAX_SCALE: u32 = 3;

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MeasuredValue(Decimal);

impl MeasuredValue {
    const FIELD: &'static str = "discounts.measured_value";

    pub fn new(value: Decimal) -> Result<Self, DomainError> {
        let value = value.normalize();
        if value.is_sign_negative() && !value.is_zero() {
            return Err(invalid(
                Self::FIELD,
                "O resultado da análise deve ser maior ou igual a zero.",
            ));
        }
        if value.scale() > MAX_SCALE {
            return Err(invalid(
                Self::FIELD,
                "O resultado da análise deve ter no máximo 3 casas decimais.",
            ));
        }
        if value >= Decimal::from(1_000_000) {
            return Err(invalid(
                Self::FIELD,
                "O resultado da análise deve ser menor que 1.000.000.",
            ));
        }
        Ok(Self(value.abs()))
    }

    pub fn value(&self) -> Decimal {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiscountPercentage(Decimal);

impl DiscountPercentage {
    const FIELD: &'static str = "discounts.discount_percentage";

    pub fn new(value: Decimal) -> Result<Self, DomainError> {
        let value = value.normalize();
        if (value.is_sign_negative() && !value.is_zero()) || value > Decimal::ONE_HUNDRED {
            return Err(invalid(
                Self::FIELD,
                "O percentual de desconto deve estar entre 0 e 100.",
            ));
        }
        if value.scale() > MAX_SCALE {
            return Err(invalid(
                Self::FIELD,
                "O percentual de desconto deve ter no máximo 3 casas decimais.",
            ));
        }
        Ok(Self(value.abs()))
    }

    pub fn value(&self) -> Decimal {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn decimal(text: &str) -> Decimal {
        Decimal::from_str(text).unwrap()
    }

    #[test]
    fn a_measured_value_is_kept_without_trailing_zeros() {
        assert_eq!(
            MeasuredValue::new(decimal("18.000")).unwrap().value(),
            decimal("18")
        );
        assert_eq!(
            MeasuredValue::new(decimal("18.000")).unwrap(),
            MeasuredValue::new(decimal("18")).unwrap()
        );
    }

    #[test]
    fn a_measured_value_is_zero_or_more_with_up_to_three_decimals() {
        assert!(MeasuredValue::new(decimal("0")).is_ok());
        assert!(MeasuredValue::new(decimal("999999.999")).is_ok());
        for value in ["-0.001", "1.0001", "1000000"] {
            assert!(
                matches!(
                    MeasuredValue::new(decimal(value)),
                    Err(DomainError::Invalid {
                        field: "discounts.measured_value",
                        ..
                    })
                ),
                "{value}"
            );
        }
    }

    #[test]
    fn a_percentage_is_between_zero_and_one_hundred_with_up_to_three_decimals() {
        assert!(DiscountPercentage::new(decimal("0")).is_ok());
        assert!(DiscountPercentage::new(decimal("100.000")).is_ok());
        assert!(DiscountPercentage::new(decimal("3.125")).is_ok());
        for value in ["-1", "100.001", "2.0005"] {
            assert!(
                matches!(
                    DiscountPercentage::new(decimal(value)),
                    Err(DomainError::Invalid {
                        field: "discounts.discount_percentage",
                        ..
                    })
                ),
                "{value}"
            );
        }
    }
}
