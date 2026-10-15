use shared_kernel::DomainError;

pub const GRAMS_PER_SACK: i128 = 60_000;

pub fn round_div(numerator: i128, denominator: i128) -> i128 {
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    if remainder.abs() * 2 >= denominator.abs() {
        if (numerator < 0) == (denominator < 0) {
            quotient + 1
        } else {
            quotient - 1
        }
    } else {
        quotient
    }
}

pub fn cents(value: i128) -> Result<i64, DomainError> {
    i64::try_from(value).map_err(|_| DomainError::Invalid {
        field: "quantity",
        message: "Quantidade ou preço grande demais.".to_string(),
    })
}

pub fn value_of(quantity: i64, price_per_sack: i64) -> Result<i64, DomainError> {
    cents(round_div(
        i128::from(quantity) * i128::from(price_per_sack),
        GRAMS_PER_SACK,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_a_quantity_at_a_price_per_sack() {
        assert_eq!(value_of(21_600_000, 6_100).unwrap(), 2_196_000);
        assert_eq!(value_of(12_000_000, 12_100).unwrap(), 2_420_000);
    }

    #[test]
    fn rounds_half_up_to_the_cent() {
        assert_eq!(value_of(30_000, 1).unwrap(), 1);
        assert_eq!(value_of(29_999, 1).unwrap(), 0);
        assert_eq!(value_of(90_000, 1).unwrap(), 2);
    }

    #[test]
    fn rounds_negative_halves_away_from_zero() {
        assert_eq!(value_of(30_000, -1).unwrap(), -1);
        assert_eq!(round_div(-5, 10), -1);
        assert_eq!(round_div(-4, 10), 0);
    }

    #[test]
    fn a_value_too_large_is_invalid() {
        assert!(matches!(
            value_of(i64::MAX, i64::MAX),
            Err(DomainError::Invalid {
                field: "quantity",
                ..
            })
        ));
    }
}
