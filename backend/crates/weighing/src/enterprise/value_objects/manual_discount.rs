use rust_decimal::{Decimal, RoundingStrategy};
use shared_kernel::DomainError;

use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::discount_values::{DiscountPercentage, DiscountWeight};

const FIELD: &str = "manual_discounts";

/// The scale's five kinds of discount, the only ones a manual ticket takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManualDiscountKind {
    Moisture,
    Impurity,
    Burnt,
    Broken,
    Damaged,
}

impl ManualDiscountKind {
    /// In the scale's order.
    pub const ALL: [Self; 5] = [
        Self::Moisture,
        Self::Impurity,
        Self::Burnt,
        Self::Broken,
        Self::Damaged,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Moisture => "moisture",
            Self::Impurity => "impurity",
            Self::Burnt => "burnt",
            Self::Broken => "broken",
            Self::Damaged => "damaged",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Moisture => "Umidade",
            Self::Impurity => "Impureza",
            Self::Burnt => "Ardido",
            Self::Broken => "Quebrado",
            Self::Damaged => "Avariado",
        }
    }

    fn field(self) -> &'static str {
        match self {
            Self::Moisture => "manual_discounts.moisture",
            Self::Impurity => "manual_discounts.impurity",
            Self::Burnt => "manual_discounts.burnt",
            Self::Broken => "manual_discounts.broken",
            Self::Damaged => "manual_discounts.damaged",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualDiscount {
    pub kind: ManualDiscountKind,
    pub percentage: Decimal,
    pub weight: DiscountWeight,
}

struct Line {
    kind: ManualDiscountKind,
    percentage: Decimal,
    exact: Decimal,
    grams: Decimal,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn to_gram(grams: Decimal) -> Decimal {
    grams.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
}

/// The kilograms of each percentage typed, worked out as the scale app does for a scale ticket
/// (`map_discounts`, `desktop/scale-app/crates/source-bj/src/mapping.rs`): every kind on the net
/// weight, the final weight rounded once to the gram, and the largest discount takes the gram
/// left over.
pub fn manual_discounts(
    direction: Direction,
    net_weight_kg: i32,
    typed: &[(ManualDiscountKind, Decimal)],
) -> Result<Vec<ManualDiscount>, DomainError> {
    let net = Decimal::from(net_weight_kg) * Decimal::ONE_THOUSAND;
    let mut lines = Vec::new();
    for kind in ManualDiscountKind::ALL {
        let Some((_, percentage)) = typed.iter().find(|(typed, _)| *typed == kind) else {
            continue;
        };
        let percentage = DiscountPercentage::new(*percentage)
            .map_err(|error| match error {
                DomainError::Invalid { message, .. } => invalid(kind.field(), &message),
                other => other,
            })?
            .value();
        if percentage.is_zero() {
            continue;
        }
        if direction == Direction::Outbound {
            return Err(invalid(FIELD, "Saída não tem desconto."));
        }
        let exact = net * percentage / Decimal::ONE_HUNDRED;
        lines.push(Line {
            kind,
            percentage,
            exact,
            grams: to_gram(exact),
        });
    }
    let above_net = || invalid(FIELD, "Os descontos somam mais de 100% do peso líquido.");
    let percentages: Decimal = lines.iter().map(|line| line.percentage).sum();
    if percentages > Decimal::ONE_HUNDRED {
        return Err(above_net());
    }
    let total: Decimal = lines.iter().map(|line| line.exact).sum();
    let rounded: Decimal = lines.iter().map(|line| line.grams).sum();
    let left_over = net - to_gram(net - total) - rounded;
    if let Some(largest) = lines.iter_mut().rev().max_by_key(|line| line.exact) {
        largest.grams = (largest.grams + left_over).max(Decimal::ZERO);
    }
    lines
        .into_iter()
        .map(|line| {
            let grams = i64::try_from(line.grams).map_err(|_| above_net())?;
            Ok(ManualDiscount {
                kind: line.kind,
                percentage: line.percentage,
                weight: DiscountWeight::from_grams(grams)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::ManualDiscountKind::{Broken, Burnt, Damaged, Impurity, Moisture};
    use super::*;

    fn typed(values: &[(ManualDiscountKind, &str)]) -> Vec<(ManualDiscountKind, Decimal)> {
        values
            .iter()
            .map(|(kind, value)| (*kind, Decimal::from_str(value).unwrap()))
            .collect()
    }

    fn grams(net_weight_kg: i32, values: &[(ManualDiscountKind, &str)]) -> Vec<i64> {
        manual_discounts(Direction::Inbound, net_weight_kg, &typed(values))
            .unwrap()
            .iter()
            .map(|discount| discount.weight.grams())
            .collect()
    }

    fn refused(
        direction: Direction,
        values: &[(ManualDiscountKind, &str)],
    ) -> (&'static str, String) {
        match manual_discounts(direction, 30_000, &typed(values)) {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn every_kind_is_taken_from_the_net_weight() {
        assert_eq!(
            grams(30_000, &[(Moisture, "4"), (Impurity, "1")]),
            [1_200_000, 300_000]
        );
        assert_eq!(
            grams(33_333, &[(Moisture, "1.125"), (Impurity, "1.375")]),
            [374_996, 458_329]
        );
    }

    #[test]
    fn the_final_weight_is_rounded_once_and_the_largest_discount_takes_the_gram_left_over() {
        assert_eq!(
            grams(30_050, &[(Moisture, "1.001"), (Impurity, "2.001")]),
            [300_801, 601_300],
            "300.800,5 g and 601.300,5 g add up to 902.101 g"
        );
        assert_eq!(
            grams(30_050, &[(Moisture, "1.001"), (Burnt, "1.001")]),
            [300_800, 300_801],
            "of two equal ones, the first in the scale's order takes it"
        );
    }

    #[test]
    fn the_kinds_come_in_the_scales_order_and_a_zero_is_no_discount() {
        let discounts = manual_discounts(
            Direction::Inbound,
            30_000,
            &typed(&[
                (Damaged, "1"),
                (Broken, "0"),
                (Moisture, "2"),
                (Burnt, "0.5"),
            ]),
        )
        .unwrap();
        let kinds: Vec<_> = discounts.iter().map(|discount| discount.kind).collect();
        assert_eq!(kinds, [Moisture, Burnt, Damaged]);
    }

    #[test]
    fn everything_may_be_discounted_and_never_more() {
        assert_eq!(
            grams(30_001, &[(Moisture, "33.333"), (Impurity, "66.667")])
                .iter()
                .sum::<i64>(),
            30_001_000
        );
        let (field, message) = refused(Direction::Inbound, &[(Moisture, "60"), (Burnt, "40.001")]);
        assert_eq!(field, "manual_discounts");
        assert_eq!(message, "Os descontos somam mais de 100% do peso líquido.");
    }

    #[test]
    fn a_wrong_percentage_names_its_kind() {
        for value in ["-1", "100.1", "1.2345"] {
            assert_eq!(
                refused(Direction::Inbound, &[(Broken, value)]).0,
                "manual_discounts.broken",
                "{value}"
            );
        }
    }

    #[test]
    fn an_exit_takes_no_discount() {
        assert_eq!(
            refused(Direction::Outbound, &[(Moisture, "1")]),
            ("manual_discounts", "Saída não tem desconto.".to_string())
        );
        assert!(
            manual_discounts(Direction::Outbound, 30_000, &typed(&[(Moisture, "0")]))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn each_kind_is_found_by_its_code() {
        for kind in ManualDiscountKind::ALL {
            assert_eq!(ManualDiscountKind::from_code(kind.code()), Some(kind));
        }
        assert_eq!(ManualDiscountKind::from_code("1"), None);
    }
}
