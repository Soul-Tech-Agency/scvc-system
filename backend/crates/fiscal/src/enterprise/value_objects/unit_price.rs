const KILOGRAMS_PER_SACK: i128 = 60;
const TEN_DECIMALS: i128 = 10_000_000_000;
const CENTS: i128 = 100;

pub fn price_per_kilogram(price_per_sack: i64) -> i64 {
    let price = i128::from(price_per_sack);
    let rounded = (2 * price + KILOGRAMS_PER_SACK) / (2 * KILOGRAMS_PER_SACK);
    i64::try_from(rounded).unwrap_or(i64::MAX)
}

/// Reais per kilogram with the ten decimals the NF-e takes, rounded half up.
pub fn exact_price_per_kilogram(price_per_sack: i64) -> String {
    let divisor = KILOGRAMS_PER_SACK * CENTS;
    let rounded = (2 * i128::from(price_per_sack) * TEN_DECIMALS + divisor) / (2 * divisor);
    format!("{}.{:010}", rounded / TEN_DECIMALS, rounded % TEN_DECIMALS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_price_per_sack_divisible_by_sixty_gives_exact_cents_per_kilogram() {
        assert_eq!(price_per_kilogram(12_000), 200);
    }

    #[test]
    fn the_price_per_kilogram_is_rounded_half_up_to_the_cent() {
        assert_eq!(price_per_kilogram(13_000), 217);
        assert_eq!(price_per_kilogram(12_030), 201);
        assert_eq!(price_per_kilogram(12_029), 200);
    }

    #[test]
    fn rounding_to_cents_makes_quantity_times_unit_price_differ_from_the_items_value() {
        let quantity_kg = 30_000;
        let value = 500 * 13_000;

        let unit_price = price_per_kilogram(13_000);

        assert_eq!(quantity_kg * unit_price, 6_510_000);
        assert_ne!(quantity_kg * unit_price, value);
    }

    #[test]
    fn the_exact_price_has_ten_decimals_and_times_the_quantity_rounds_to_the_items_value() {
        for (per_sack, exact) in [
            (13_000, "2.1666666667"),
            (12_000, "2.0000000000"),
            (12_029, "2.0048333333"),
            (1, "0.0001666667"),
        ] {
            assert_eq!(exact_price_per_kilogram(per_sack), exact);
        }
        let units: i128 = exact_price_per_kilogram(13_000)
            .replace('.', "")
            .parse()
            .unwrap();
        let cent = TEN_DECIMALS / CENTS;
        assert_eq!((30_000 * units + cent / 2) / cent, 6_500_000);
    }
}
