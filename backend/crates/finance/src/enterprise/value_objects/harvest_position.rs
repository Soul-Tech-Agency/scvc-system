use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, round_div};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Traded {
    quantity: i64,
    unpriced: i64,
    priced_quantity: i128,
    priced_value: i128,
}

impl Traded {
    pub fn add(&mut self, quantity: i64, value: Option<i64>) {
        self.quantity += quantity;
        match value {
            Some(value) => {
                self.priced_quantity += i128::from(quantity);
                self.priced_value += i128::from(value);
            }
            None => self.unpriced += quantity,
        }
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn unpriced(&self) -> i64 {
        self.unpriced
    }

    fn is_priced(&self) -> bool {
        self.priced_quantity > 0
    }

    pub fn average_price(&self) -> Option<i64> {
        if !self.is_priced() {
            return None;
        }
        i64::try_from(round_div(
            self.priced_value.checked_mul(GRAMS_PER_SACK)?,
            self.priced_quantity,
        ))
        .ok()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HarvestPosition {
    pub bought: Traded,
    pub sold: Traded,
    pub to_deliver: i64,
    pub to_receive: i64,
    pub company_stock: i64,
}

impl HarvestPosition {
    fn spread(&self) -> Option<(i128, i128)> {
        if !self.bought.is_priced() || !self.sold.is_priced() {
            return None;
        }
        let numerator = self
            .sold
            .priced_value
            .checked_mul(self.bought.priced_quantity)?
            .checked_sub(
                self.bought
                    .priced_value
                    .checked_mul(self.sold.priced_quantity)?,
            )?;
        let denominator = self
            .sold
            .priced_quantity
            .checked_mul(self.bought.priced_quantity)?;
        Some((numerator, denominator))
    }

    pub fn gain_per_sack(&self) -> Option<i64> {
        let (numerator, denominator) = self.spread()?;
        i64::try_from(round_div(
            numerator.checked_mul(GRAMS_PER_SACK)?,
            denominator,
        ))
        .ok()
    }

    pub fn gross_result(&self) -> Option<i64> {
        let (numerator, denominator) = self.spread()?;
        let matched = self.bought.priced_quantity.min(self.sold.priced_quantity);
        i64::try_from(round_div(numerator.checked_mul(matched)?, denominator)).ok()
    }

    pub fn uncovered(&self) -> i64 {
        self.to_deliver - (self.company_stock + self.to_receive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SACK: i64 = 60_000;

    fn traded(lines: &[(i64, Option<i64>)]) -> Traded {
        let mut traded = Traded::default();
        for (sacks, price) in lines {
            traded.add(sacks * SACK, price.map(|price| sacks * price));
        }
        traded
    }

    fn example() -> HarvestPosition {
        HarvestPosition {
            bought: traded(&[(1_000, Some(11_400)), (3_000, Some(11_600))]),
            sold: traded(&[(1_500, Some(11_900)), (1_500, Some(12_100))]),
            to_deliver: 2_000 * SACK,
            to_receive: 500 * SACK,
            company_stock: 1_000 * SACK,
        }
    }

    #[test]
    fn the_example_gains_four_fifty_per_sack_on_three_thousand_sacks() {
        let position = example();

        assert_eq!(position.bought.quantity(), 4_000 * SACK);
        assert_eq!(position.bought.average_price(), Some(11_550));
        assert_eq!(position.sold.average_price(), Some(12_000));
        assert_eq!(position.gain_per_sack(), Some(450));
        assert_eq!(position.gross_result(), Some(1_350_000));
        assert_eq!(position.uncovered(), 500 * SACK);
    }

    #[test]
    fn unpriced_quantities_count_apart_and_leave_the_averages() {
        let bought = traded(&[(1_000, Some(11_400)), (3_000, Some(11_600)), (200, None)]);

        assert_eq!(bought.quantity(), 4_200 * SACK);
        assert_eq!(bought.unpriced(), 200 * SACK);
        assert_eq!(bought.average_price(), Some(11_550));
    }

    #[test]
    fn without_prices_on_one_side_there_is_no_gain_or_result() {
        let position = HarvestPosition {
            sold: Traded::default(),
            ..example()
        };

        assert_eq!(position.sold.average_price(), None);
        assert_eq!(position.gain_per_sack(), None);
        assert_eq!(position.gross_result(), None);
        let farm = HarvestPosition {
            bought: traded(&[(100, None)]),
            ..example()
        };
        assert_eq!(farm.bought.average_price(), None);
        assert_eq!(farm.gain_per_sack(), None);
        assert_eq!(farm.sold.average_price(), Some(12_000));
    }

    #[test]
    fn a_negative_gain_is_a_loss() {
        let position = HarvestPosition {
            sold: traded(&[(3_000, Some(11_000))]),
            ..example()
        };

        assert_eq!(position.gain_per_sack(), Some(-550));
        assert_eq!(position.gross_result(), Some(-1_650_000));
    }

    #[test]
    fn the_result_comes_from_the_exact_averages() {
        let position = HarvestPosition {
            bought: traded(&[(1, Some(10_000)), (2, Some(10_001))]),
            sold: traded(&[(3, Some(10_100))]),
            ..example()
        };

        assert_eq!(position.bought.average_price(), Some(10_001));
        assert_eq!(position.gain_per_sack(), Some(99));
        assert_eq!(position.gross_result(), Some(298));
    }

    #[test]
    fn the_uncovered_is_short_extra_or_zero() {
        let short = example();
        let extra = HarvestPosition {
            company_stock: 2_000 * SACK,
            ..example()
        };
        let covered = HarvestPosition {
            company_stock: 1_500 * SACK,
            ..example()
        };

        assert_eq!(short.uncovered(), 500 * SACK);
        assert_eq!(extra.uncovered(), -500 * SACK);
        assert_eq!(covered.uncovered(), 0);
    }

    #[test]
    fn a_result_too_large_is_none() {
        let mut bought = Traded::default();
        bought.add(2_000_000_000_000_000, Some(0));
        let mut sold = Traded::default();
        sold.add(1_000_000_000_000_000, Some(i64::MAX));
        sold.add(1_000_000_000_000_000, Some(i64::MAX));
        let position = HarvestPosition {
            bought,
            sold,
            ..example()
        };

        assert_eq!(position.gross_result(), None);
    }
}
