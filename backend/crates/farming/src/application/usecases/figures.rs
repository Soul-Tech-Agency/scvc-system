use shared_kernel::DomainError;

use crate::application::repositories::traits::harvest_record_repository::HarvestTotals;
use crate::enterprise::value_objects::area_unit::AreaUnit;

const SACK_GRAMS: i128 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerArea {
    pub hectare: Option<i64>,
    pub alqueire_paulista: Option<i64>,
    pub alqueire_mineiro: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Figures {
    pub planted_area_m2: i64,
    pub total: i64,
    pub cost_per_area: PerArea,
    pub net_grams: i64,
    pub final_grams: i64,
    pub sacks: Option<i64>,
    pub sacks_per_area: PerArea,
    pub cost_per_sack: Option<i64>,
}

fn ratio(numerator: i128, denominator: i128) -> Option<i64> {
    if denominator == 0 {
        return None;
    }
    i64::try_from((numerator * 2 + denominator) / (denominator * 2)).ok()
}

fn per_area(numerator: i128, denominator: i128) -> PerArea {
    let of = |unit: AreaUnit| ratio(numerator * i128::from(unit.square_meters()), denominator);
    PerArea {
        hectare: of(AreaUnit::Hectare),
        alqueire_paulista: of(AreaUnit::AlqueirePaulista),
        alqueire_mineiro: of(AreaUnit::AlqueireMineiro),
    }
}

pub fn overflow() -> DomainError {
    DomainError::Rule {
        code: "planting_cost_overflow",
        message: "O custo do plantio passa do limite suportado.".to_string(),
    }
}

pub fn checked(total: Option<i64>) -> Result<i64, DomainError> {
    total.ok_or_else(overflow)
}

impl Figures {
    pub fn new(planted_area_m2: i64, total: i64, harvested: HarvestTotals) -> Self {
        let area = i128::from(planted_area_m2);
        let final_grams = i128::from(harvested.final_grams);
        let harvested_any = harvested.final_grams > 0;
        let none = PerArea {
            hectare: None,
            alqueire_paulista: None,
            alqueire_mineiro: None,
        };
        Self {
            planted_area_m2,
            total,
            cost_per_area: per_area(i128::from(total), area),
            net_grams: harvested.net_grams,
            final_grams: harvested.final_grams,
            sacks: harvested_any
                .then(|| ratio(final_grams * 100, SACK_GRAMS))
                .flatten(),
            sacks_per_area: if harvested_any {
                per_area(final_grams * 100, SACK_GRAMS * area)
            } else {
                none
            },
            cost_per_sack: ratio(i128::from(total) * SACK_GRAMS, final_grams),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn talhao_a_yields_14_520_sacks_and_costs_45_reais_per_sack() {
        let figures = Figures::new(
            2_420_000,
            65_340_000,
            HarvestTotals {
                net_grams: 900_000_000,
                final_grams: 871_200_000,
            },
        );

        assert_eq!(figures.sacks, Some(1_452_000));
        assert_eq!(
            figures.sacks_per_area,
            PerArea {
                hectare: Some(6_000),
                alqueire_paulista: Some(14_520),
                alqueire_mineiro: Some(29_040),
            }
        );
        assert_eq!(figures.cost_per_area.hectare, Some(270_000));
        assert_eq!(figures.cost_per_sack, Some(4_500));
        assert_eq!(figures.net_grams, 900_000_000);
    }

    #[test]
    fn without_colheita_only_the_cost_figures_are_given() {
        let figures = Figures::new(10_000, 100, HarvestTotals::default());

        assert_eq!(figures.cost_per_area.hectare, Some(100));
        assert_eq!(figures.sacks, None);
        assert_eq!(figures.sacks_per_area.hectare, None);
        assert_eq!(figures.cost_per_sack, None);
    }

    #[test]
    fn ratios_round_half_up() {
        assert_eq!(ratio(5, 2), Some(3));
        assert_eq!(ratio(4, 3), Some(1));
        assert_eq!(ratio(5, 3), Some(2));
        assert_eq!(ratio(1, 0), None);
    }
}
