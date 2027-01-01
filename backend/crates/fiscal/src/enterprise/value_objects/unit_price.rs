use shared_kernel::nfe::NoteItem;

const KILOGRAMS_PER_SACK: i128 = 60;
const TEN_DECIMALS: i128 = 10_000_000_000;
const CENTS: i128 = 100;
/// A cent, in the ten-thousandths of a quantity times the ten-billionths of a real of a price.
const CENT: i128 = 1_000_000_000_000;
/// A hundredth of a sack, in ten-thousandths of a kilogram: a note may give its sacks with two
/// decimals.
const SACK_STEP: i128 = 6_000;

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

/// What an item weighs, in ten-thousandths of a kilogram, and the kilograms of its unit: KG, TON, or
/// SC when the note's own kilograms say that its sacks have 60.
fn weight(item: &NoteItem) -> Option<(i128, i128)> {
    let quantity = i128::from(item.quantity);
    match item.unit.to_uppercase().as_str() {
        "KG" => Some((quantity, 1)),
        "TON" => Some((quantity * 1_000, 1_000)),
        "SC" => item
            .kilograms
            .map(i128::from)
            .filter(|kilograms| (kilograms - quantity * KILOGRAMS_PER_SACK).abs() < SACK_STEP)
            .map(|kilograms| (kilograms, KILOGRAMS_PER_SACK)),
        _ => None,
    }
}

fn half_up(amount: i128, divisor: i128) -> Option<i64> {
    i64::try_from((2 * amount + divisor) / (2 * divisor))
        .ok()
        .filter(|rounded| *rounded > 0)
}

/// The grams of a note's item; `None` when its unit leaves a doubt.
pub fn grams(item: &NoteItem) -> Option<i64> {
    let (weight, _) = weight(item)?;
    half_up(weight, 10)
}

/// The price of a sack of 60 kg of a note's item, in cents; `None` when its unit leaves a doubt.
pub fn price_per_sack(item: &NoteItem) -> Option<i64> {
    let (_, kilograms) = weight(item)?;
    half_up(
        i128::from(item.unit_price) * KILOGRAMS_PER_SACK * CENTS,
        kilograms * TEN_DECIMALS,
    )
}

/// What an item brings to the stock, in the unit that its product is kept in: grams, milliliters,
/// or units. `None` where the note leaves a doubt; no weight is ever assumed for a bag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockQuantities {
    pub kilogram: Option<i64>,
    pub liter: Option<i64>,
    pub unit: Option<i64>,
}

impl From<&NoteItem> for StockQuantities {
    fn from(item: &NoteItem) -> Self {
        let quantity = i128::from(item.quantity);
        let unit = item.unit.to_uppercase();
        let kilograms = match unit.as_str() {
            "KG" => Some(quantity),
            "TON" => Some(quantity * 1_000),
            _ => item.kilograms.map(i128::from),
        };
        Self {
            kilogram: kilograms.and_then(|kilograms| half_up(kilograms, 10)),
            liter: (unit == "L")
                .then_some(quantity)
                .and_then(|liters| half_up(liters, 10)),
            unit: (unit == "UN" && quantity % 10_000 == 0)
                .then_some(quantity)
                .and_then(|units| half_up(units, 10_000)),
        }
    }
}

/// The quantity of an item times its price, in cents, rounded half up.
pub fn item_cost(item: &NoteItem) -> Option<i64> {
    half_up(
        i128::from(item.quantity) * i128::from(item.unit_price),
        CENT,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An item with its quantity in ten-thousandths, its price in ten-billionths of a real, and its
    /// taxable quantity in kilograms.
    fn item(unit: &str, quantity: i64, unit_price: i64, kilograms: Option<i64>) -> NoteItem {
        NoteItem {
            description: "MILHO EM GRAOS".to_string(),
            ncm: None,
            unit: unit.to_string(),
            quantity,
            unit_price,
            kilograms: kilograms.map(|kilograms| kilograms * 10_000),
        }
    }

    #[test]
    fn kilos_tons_and_sacks_of_sixty_give_the_same_grams_and_price() {
        for item in [
            item("KG", 300_000_000, 10_000_000_000, None),
            item("kg", 300_000_000, 10_000_000_000, Some(30_000)),
            item("TON", 300_000, 10_000_000_000_000, Some(30_000)),
            item("SC", 5_000_000, 600_000_000_000, Some(30_000)),
        ] {
            assert_eq!(grams(&item), Some(30_000_000), "{item:?}");
            assert_eq!(price_per_sack(&item), Some(6_000), "{item:?}");
        }
    }

    #[test]
    fn a_unit_that_leaves_a_doubt_gives_nothing() {
        for item in [
            item("BAG", 250_000, 12_000_000_000_000, Some(1_500)),
            item("SC", 5_000_000, 600_000_000_000, None),
            item("SC", 5_000_000, 600_000_000_000, Some(25_000)),
            item("SC", 1_833_000, 600_000_000_000, Some(11_000)),
            item("KG", 0, 0, None),
        ] {
            assert_eq!(grams(&item), None, "{item:?}");
            assert_eq!(price_per_sack(&item), None, "{item:?}");
        }
    }

    #[test]
    fn sacks_with_two_decimals_weigh_what_the_note_says_in_kilograms() {
        let item = item("SC", 1_833_300, 600_000_000_000, Some(11_000));

        assert_eq!(grams(&item), Some(11_000_000));
    }

    #[test]
    fn the_price_of_a_sack_is_rounded_half_up_to_the_cent() {
        for (unit_price, cents) in [
            (10_333_000_000, 6_200),
            (10_000_833_333, 6_000),
            (10_000_833_334, 6_001),
        ] {
            assert_eq!(
                price_per_sack(&item("KG", 10_000, unit_price, None)),
                Some(cents),
                "{unit_price}"
            );
        }
    }

    #[test]
    fn an_item_fills_the_stock_only_in_a_unit_the_note_says() {
        for (unit, quantity, kilograms, filled) in [
            ("KG", 105_000, None, (Some(10_500), None, None)),
            ("ton", 100_000, None, (Some(10_000_000), None, None)),
            ("SC", 400_000, None, (None, None, None)),
            ("SC", 400_000, Some(1_000), (Some(1_000_000), None, None)),
            ("BAG", 20_000, Some(1_500), (Some(1_500_000), None, None)),
            ("L", 10_000_000, None, (None, Some(1_000_000), None)),
            ("UN", 120_000, None, (None, None, Some(12))),
            ("UN", 125_000, None, (None, None, None)),
            ("CX", 120_000, None, (None, None, None)),
            ("KG", 0, None, (None, None, None)),
        ] {
            let quantities = StockQuantities::from(&item(unit, quantity, 1, kilograms));

            assert_eq!(
                (quantities.kilogram, quantities.liter, quantities.unit),
                filled,
                "{unit} {quantity} {kilograms:?}"
            );
        }
    }

    #[test]
    fn the_cost_of_an_item_is_rounded_half_up_to_the_cent() {
        for (quantity, unit_price, cents) in [
            (100_000, 25_000_000_000_000, Some(2_500_000)),
            (10_000_000, 60_000_000_000, Some(600_000)),
            (10_000, 10_050_000_000, Some(101)),
            (10_000, 10_049_999_999, Some(100)),
            (10_000, 0, None),
        ] {
            assert_eq!(
                item_cost(&item("UN", quantity, unit_price, None)),
                cents,
                "{quantity} {unit_price}"
            );
        }
    }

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
