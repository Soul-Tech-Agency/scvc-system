use rust_decimal::Decimal;
use shared_kernel::DomainError;

pub(crate) const MAX_MEASURED_VALUE: Decimal = Decimal::from_parts(999_999_999, 0, 0, false, 3);
pub(crate) const MAX_PERCENTAGE: Decimal = Decimal::from_parts(100, 0, 0, false, 0);

pub(crate) fn checked_decimal(
    value: Decimal,
    field: &'static str,
    max: Decimal,
) -> Result<Decimal, DomainError> {
    if value.normalize().scale() > 3 {
        return Err(DomainError::invalid(
            field,
            "Use no máximo 3 casas decimais.",
        ));
    }
    if value.is_sign_negative() && !value.is_zero() || value > max {
        return Err(DomainError::invalid(
            field,
            format!("O valor deve estar entre 0 e {max}."),
        ));
    }
    let mut value = value;
    value.rescale(3);
    Ok(value)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn decimal(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }

    #[test]
    fn accepts_three_places_within_the_range_and_keeps_the_column_scale() {
        assert_eq!(
            checked_decimal(decimal("18.0"), "measured_value", MAX_MEASURED_VALUE)
                .unwrap()
                .to_string(),
            "18.000"
        );
        assert!(
            checked_decimal(decimal("999999.999"), "measured_value", MAX_MEASURED_VALUE).is_ok()
        );
        assert!(checked_decimal(decimal("100"), "discount_percentage", MAX_PERCENTAGE).is_ok());
        assert!(checked_decimal(decimal("0"), "discount_percentage", MAX_PERCENTAGE).is_ok());
    }

    #[test]
    fn rejects_more_places_negatives_and_values_above_the_column() {
        for (value, max) in [
            ("1.2345", MAX_MEASURED_VALUE),
            ("-0.001", MAX_MEASURED_VALUE),
            ("1000000", MAX_MEASURED_VALUE),
            ("100.001", MAX_PERCENTAGE),
        ] {
            assert!(matches!(
                checked_decimal(decimal(value), "measured_value", max),
                Err(DomainError::Invalid {
                    field: "measured_value",
                    ..
                })
            ));
        }
    }
}
