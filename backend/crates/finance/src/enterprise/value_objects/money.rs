const GRAMS_PER_SACK: i128 = 60_000;

pub(crate) const MAX_AMOUNT: i64 = 1_000_000_000_000_000;

pub(crate) fn value_of(quantity_grams: i64, price_per_sack: i64) -> Option<i64> {
    if quantity_grams < 0 || price_per_sack < 0 {
        return None;
    }
    let product = i128::from(quantity_grams) * i128::from(price_per_sack);
    let rounded = (product + GRAMS_PER_SACK / 2) / GRAMS_PER_SACK;
    i64::try_from(rounded).ok().filter(|v| *v <= MAX_AMOUNT)
}

pub(crate) fn sum(values: impl IntoIterator<Item = i64>) -> Option<i64> {
    values
        .into_iter()
        .try_fold(0i64, |total, value| total.checked_add(value))
        .filter(|total| *total <= MAX_AMOUNT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_a_quantity_at_a_price_per_sack() {
        assert_eq!(value_of(21_600_000, 6_100), Some(2_196_000));
        assert_eq!(value_of(12_000_000, 12_100), Some(2_420_000));
    }

    #[test]
    fn rounds_half_up_to_the_cent() {
        assert_eq!(value_of(30_000, 1), Some(1));
        assert_eq!(value_of(29_999, 1), Some(0));
        assert_eq!(value_of(90_000, 1), Some(2));
    }

    #[test]
    fn refuses_overflow_and_negatives() {
        assert_eq!(value_of(i64::MAX, i64::MAX), None);
        assert_eq!(value_of(-1, 100), None);
        assert_eq!(sum([i64::MAX, 1]), None);
        assert_eq!(sum([1, 2, 3]), Some(6));
    }
}
