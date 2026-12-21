use shared_kernel::DomainError;

use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, round_div};

fn too_large() -> DomainError {
    DomainError::Invalid {
        field: "position",
        message: "Os valores da posição passam do limite de cálculo.".to_string(),
    }
}

pub fn to_cents(value: i128) -> Result<i64, DomainError> {
    i64::try_from(value).map_err(|_| too_large())
}

pub fn checked_total(values: impl IntoIterator<Item = i128>) -> Result<i64, DomainError> {
    let total = values
        .into_iter()
        .try_fold(0_i128, |total, value| total.checked_add(value))
        .ok_or_else(too_large)?;
    to_cents(total)
}

pub fn reference_value(debt_grams: i64, price_per_sack: i64) -> Result<i64, DomainError> {
    let product = i128::from(debt_grams)
        .checked_mul(i128::from(price_per_sack))
        .ok_or_else(too_large)?;
    to_cents(round_div(product, GRAMS_PER_SACK))
}

pub fn net(company_owes: i64, shareholder_owes: i64) -> Result<i64, DomainError> {
    to_cents(i128::from(company_owes) - i128::from(shareholder_owes))
}

pub fn debt_grams(balance: i64) -> Result<i64, DomainError> {
    balance.checked_neg().ok_or_else(too_large)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_too_large<T: std::fmt::Debug>(result: Result<T, DomainError>) -> bool {
        matches!(
            result,
            Err(DomainError::Invalid {
                field: "position",
                ..
            })
        )
    }

    #[test]
    fn values_the_grain_debt_at_the_reference_price_half_up_to_the_cent() {
        assert_eq!(reference_value(180_379_800, 6_000).unwrap(), 18_037_980);
        assert_eq!(reference_value(30_000, 1).unwrap(), 1);
        assert_eq!(reference_value(29_999, 1).unwrap(), 0);
    }

    #[test]
    fn the_net_is_what_the_company_owes_minus_what_the_shareholder_owes() {
        assert_eq!(net(15_000_000, 22_037_980).unwrap(), -7_037_980);
        assert_eq!(net(4_000_000, 1_000_000).unwrap(), 3_000_000);
        assert_eq!(net(1_000, 1_000).unwrap(), 0);
    }

    #[test]
    fn sums_every_value() {
        assert_eq!(checked_total([1, 2, 3]).unwrap(), 6);
        assert_eq!(checked_total(std::iter::empty()).unwrap(), 0);
    }

    #[test]
    fn a_total_above_the_largest_amount_is_invalid() {
        assert!(is_too_large(checked_total([i128::from(i64::MAX), 1])));
        assert!(is_too_large(checked_total([i128::MAX, 1])));
        assert!(is_too_large(reference_value(i64::MAX, i64::MAX)));
        assert!(is_too_large(net(i64::MIN, 1)));
        assert!(is_too_large(debt_grams(i64::MIN)));
    }

    #[test]
    fn the_debt_is_the_negative_balance_as_a_positive_quantity() {
        assert_eq!(debt_grams(-180_379_800).unwrap(), 180_379_800);
    }
}
