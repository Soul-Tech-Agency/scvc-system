const KILOGRAMS_PER_SACK: i128 = 60;

pub fn price_per_kilogram(price_per_sack: i64) -> i64 {
    let price = i128::from(price_per_sack);
    let rounded = (2 * price + KILOGRAMS_PER_SACK) / (2 * KILOGRAMS_PER_SACK);
    i64::try_from(rounded).unwrap_or(i64::MAX)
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
}
