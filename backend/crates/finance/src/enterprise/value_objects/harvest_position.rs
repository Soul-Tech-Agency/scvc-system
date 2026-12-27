use shared_kernel::DomainError;

use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, round_div};
use crate::enterprise::value_objects::value_left::ValueLeft;

pub fn checked_sum(values: impl IntoIterator<Item = i64>) -> Result<i64, DomainError> {
    values
        .into_iter()
        .try_fold(0_i64, |total, value| total.checked_add(value))
        .ok_or_else(too_large)
}

fn too_large() -> DomainError {
    DomainError::Invalid {
        field: "quantity",
        message: "Quantidade grande demais.".to_string(),
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Traded {
    quantity: i64,
    unpriced: i64,
    priced_quantity: i128,
    priced_value: i128,
}

impl Traded {
    pub fn add(&mut self, quantity: i64, value: Option<i64>) -> Result<(), DomainError> {
        self.quantity = checked_sum([self.quantity, quantity])?;
        match value {
            Some(value) => {
                self.priced_quantity += i128::from(quantity);
                self.priced_value += i128::from(value);
            }
            None => self.unpriced = checked_sum([self.unpriced, quantity])?,
        }
        Ok(())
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
    /// The contracts by value, in no saca figure, nor in the API's answer until slice 6 of #149.
    pub to_deliver_by_value: ValueLeft,
    pub to_receive_by_value: ValueLeft,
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

    pub fn uncovered(&self) -> Result<i64, DomainError> {
        checked_sum([self.company_stock, self.to_receive])
            .and_then(|covered| self.to_deliver.checked_sub(covered).ok_or_else(too_large))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SACK: i64 = 60_000;

    fn traded(lines: &[(i64, Option<i64>)]) -> Traded {
        let mut traded = Traded::default();
        for (sacks, price) in lines {
            traded
                .add(sacks * SACK, price.map(|price| sacks * price))
                .unwrap();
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
            ..HarvestPosition::default()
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
        assert_eq!(position.uncovered().unwrap(), 500 * SACK);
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

        assert_eq!(short.uncovered().unwrap(), 500 * SACK);
        assert_eq!(extra.uncovered().unwrap(), -500 * SACK);
        assert_eq!(covered.uncovered().unwrap(), 0);
    }

    #[test]
    fn a_result_too_large_is_none() {
        let mut bought = Traded::default();
        bought.add(2_000_000_000_000_000, Some(0)).unwrap();
        let mut sold = Traded::default();
        sold.add(1_000_000_000_000_000, Some(i64::MAX)).unwrap();
        sold.add(1_000_000_000_000_000, Some(i64::MAX)).unwrap();
        let position = HarvestPosition {
            bought,
            sold,
            ..example()
        };

        assert_eq!(position.gross_result(), None);
    }

    #[test]
    fn a_quantity_too_large_to_sum_is_invalid() {
        let mut traded = Traded::default();
        traded.add(i64::MAX, None).unwrap();

        assert!(matches!(
            traded.add(1, Some(0)),
            Err(DomainError::Invalid {
                field: "quantity",
                ..
            })
        ));
        let position = HarvestPosition {
            to_deliver: -2,
            company_stock: i64::MAX,
            ..example()
        };
        assert!(position.uncovered().is_err());
        assert!(checked_sum([i64::MAX, 1]).is_err());
        assert_eq!(checked_sum([1, 2, 3]).unwrap(), 6);
    }
}
