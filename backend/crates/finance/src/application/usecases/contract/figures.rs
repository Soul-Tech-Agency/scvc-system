use std::collections::HashMap;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::contract_repository::ContractTotals;
use crate::application::usecases::Repositories;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_link::ContractLink;
use crate::enterprise::entities::quality_standard::QualityItems;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, round_div};
use crate::enterprise::value_objects::pricing::Pricing;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContractFigures {
    pub delivered: i64,
    pub fixed: i64,
    pub covered: i64,
    pub uncovered: i64,
    pub effective_price: Option<i64>,
    pub unpriced_delivered: Option<i64>,
    pub average_linked_price: Option<i64>,
    pub margin_per_sack: Option<i64>,
    pub margin_total: Option<i64>,
    pub margin_partial: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractView {
    pub contract: Contract,
    pub figures: ContractFigures,
    pub quality_items: QualityItems,
}

#[derive(Debug, Clone, Copy)]
struct Side {
    price: Option<i64>,
    priced: i128,
    covered: i128,
}

impl Side {
    fn of(contract: &Contract, totals: &ContractTotals) -> Self {
        let covered = i128::from(totals.covered);
        match (contract.pricing(), contract.kind()) {
            (Pricing::Fixed(price), _) => Self {
                price: Some(price),
                priced: covered,
                covered,
            },
            (Pricing::ToBeFixed, ContractKind::Purchase) => Self {
                price: totals.average_price,
                priced: i128::from(totals.priced_quantity),
                covered,
            },
            (Pricing::ToBeFixed, ContractKind::Sale) => Self {
                price: totals.fixation_average_price,
                priced: i128::from(totals.fixed),
                covered,
            },
        }
    }

    fn fraction(&self) -> (i128, i128) {
        if self.covered <= 0 || self.priced >= self.covered {
            (1, 1)
        } else {
            (self.priced.max(0), self.covered)
        }
    }
}

fn smaller(a: (i128, i128), b: (i128, i128)) -> (i128, i128) {
    if a.0 * b.1 <= b.0 * a.1 { a } else { b }
}

pub fn compute(
    contract: &Contract,
    totals: &ContractTotals,
    links: &[ContractLink],
    others: &HashMap<Uuid, (Contract, ContractTotals)>,
) -> ContractFigures {
    let own = Side::of(contract, totals);
    let mut linked_quantity: i128 = 0;
    let mut linked_amount: i128 = 0;
    let mut margin_total: Option<i128> = Some(0);
    let mut partial = false;
    let mut any_priced_link = false;
    for link in links.iter().filter(|link| link.touches(contract.id())) {
        let Some((other_contract, other_totals)) = others.get(&link.other_side(contract.id()))
        else {
            continue;
        };
        let other = Side::of(other_contract, other_totals);
        let quantity = i128::from(link.quantity());
        let (own_fraction, other_fraction) = (own.fraction(), other.fraction());
        if own_fraction.0 < own_fraction.1 || other_fraction.0 < other_fraction.1 {
            partial = true;
        }
        let Some(other_price) = other.price else {
            partial = true;
            continue;
        };
        linked_quantity += quantity;
        linked_amount += quantity * i128::from(other_price);
        let Some(own_price) = own.price else {
            continue;
        };
        any_priced_link = true;
        let difference = match contract.kind() {
            ContractKind::Sale => i128::from(own_price) - i128::from(other_price),
            ContractKind::Purchase => i128::from(other_price) - i128::from(own_price),
        };
        let fraction = smaller(own_fraction, other_fraction);
        margin_total = margin_total.and_then(|total| {
            let numerator = quantity.checked_mul(fraction.0)?.checked_mul(difference)?;
            total.checked_add(round_div(numerator, fraction.1 * GRAMS_PER_SACK))
        });
    }
    if own.price.is_none() && links.iter().any(|link| link.touches(contract.id())) {
        partial = true;
    }
    let average_linked_price = (linked_quantity > 0)
        .then(|| round_div(linked_amount, linked_quantity))
        .and_then(|price| i64::try_from(price).ok());
    let margin_per_sack = match (own.price, average_linked_price) {
        (Some(own_price), Some(average)) if any_priced_link => Some(match contract.kind() {
            ContractKind::Sale => own_price - average,
            ContractKind::Purchase => average - own_price,
        }),
        _ => None,
    };
    ContractFigures {
        delivered: totals.delivered,
        fixed: totals.fixed,
        covered: totals.covered,
        uncovered: contract.quantity() - totals.covered,
        effective_price: own.price,
        unpriced_delivered: (contract.kind() == ContractKind::Sale
            && contract.pricing().is_to_be_fixed())
        .then_some(totals.unpriced_delivered),
        average_linked_price,
        margin_per_sack,
        margin_total: margin_per_sack
            .and(margin_total)
            .and_then(|total| i64::try_from(total).ok()),
        margin_partial: partial,
    }
}

pub async fn views(
    repositories: &Repositories,
    company_id: Uuid,
    contracts: Vec<Contract>,
) -> Result<Vec<ContractView>, UseCaseError> {
    if contracts.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = contracts.iter().map(Contract::id).collect();
    let totals = repositories.contracts.totals(company_id, &ids).await?;
    let sale_ids: Vec<Uuid> = contracts
        .iter()
        .filter(|contract| contract.kind() == ContractKind::Sale)
        .map(Contract::id)
        .collect();
    let mut qualities = repositories
        .quality_standards
        .of_contracts(company_id, &sale_ids)
        .await?;
    let links = repositories.links.of_contracts(company_id, &ids).await?;
    let mut other_ids: Vec<Uuid> = links
        .iter()
        .flat_map(|link| [link.sale_contract_id(), link.purchase_contract_id()])
        .collect();
    other_ids.sort();
    other_ids.dedup();
    let other_totals = if other_ids.is_empty() {
        HashMap::new()
    } else {
        repositories
            .contracts
            .totals(company_id, &other_ids)
            .await?
    };
    let others: HashMap<Uuid, (Contract, ContractTotals)> = if other_ids.is_empty() {
        HashMap::new()
    } else {
        repositories
            .contracts
            .find_many(company_id, &other_ids)
            .await?
            .into_iter()
            .map(|other| {
                let totals = other_totals.get(&other.id()).copied().unwrap_or_default();
                (other.id(), (other, totals))
            })
            .collect()
    };
    Ok(contracts
        .into_iter()
        .map(|contract| {
            let own_totals = totals.get(&contract.id()).copied().unwrap_or_default();
            let figures = compute(&contract, &own_totals, &links, &others);
            let quality_items = qualities.remove(&contract.id()).unwrap_or_default();
            ContractView {
                contract,
                figures,
                quality_items,
            }
        })
        .collect())
}

pub async fn view(
    repositories: &Repositories,
    company_id: Uuid,
    contract: Contract,
) -> Result<ContractView, UseCaseError> {
    views(repositories, company_id, vec![contract.clone()])
        .await?
        .into_iter()
        .next()
        .ok_or(UseCaseError::NotFound("contract"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::enterprise::value_objects::payment_modality::PaymentModality;

    fn totals(covered: i64) -> ContractTotals {
        ContractTotals {
            covered,
            ..ContractTotals::default()
        }
    }

    #[test]
    fn a_fixed_sale_covered_by_a_fixed_purchase_has_the_full_margin() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let sale = kit.contract(
            ContractKind::Sale,
            10_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        let others = HashMap::from([
            (purchase.id(), (purchase.clone(), totals(sacks(500)))),
            (sale.id(), (sale.clone(), totals(sacks(500)))),
        ]);

        let sale_figures = compute(
            &sale,
            &totals(sacks(500)),
            std::slice::from_ref(&link),
            &others,
        );
        let purchase_figures = compute(&purchase, &totals(sacks(500)), &[link], &others);

        assert_eq!(sale_figures.covered, sacks(500));
        assert_eq!(sale_figures.uncovered, sacks(9_500));
        assert_eq!(sale_figures.average_linked_price, Some(6_000));
        assert_eq!(sale_figures.margin_per_sack, Some(500));
        assert_eq!(sale_figures.margin_total, Some(250_000));
        assert!(!sale_figures.margin_partial);
        assert_eq!(purchase_figures.uncovered, 0);
        assert_eq!(purchase_figures.margin_per_sack, Some(500));
        assert_eq!(purchase_figures.margin_total, Some(250_000));
    }

    #[test]
    fn a_sale_to_be_fixed_uses_what_is_fixed_and_is_partial() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let sale = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let link =
            ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(1_000)).unwrap();
        let others = HashMap::from([(purchase.id(), (purchase.clone(), totals(sacks(1_000))))]);
        let half_fixed = ContractTotals {
            covered: sacks(1_000),
            fixed: sacks(500),
            fixation_average_price: Some(6_600),
            ..ContractTotals::default()
        };

        let figures = compute(&sale, &half_fixed, std::slice::from_ref(&link), &others);
        let nothing_fixed = compute(&sale, &totals(sacks(1_000)), &[link], &others);

        assert_eq!(figures.effective_price, Some(6_600));
        assert_eq!(figures.margin_per_sack, Some(600));
        assert_eq!(figures.margin_total, Some(300_000));
        assert!(figures.margin_partial);
        assert_eq!(figures.unpriced_delivered, Some(0));
        assert_eq!(nothing_fixed.effective_price, None);
        assert_eq!(nothing_fixed.margin_per_sack, None);
        assert_eq!(nothing_fixed.margin_total, None);
        assert!(nothing_fixed.margin_partial);
    }

    fn fixed_contract(kit: &Kit, kind: ContractKind, count: i64, price: i64) -> Contract {
        kit.contract(
            kind,
            count,
            Pricing::Fixed(price),
            PaymentModality::OnDelivery,
            None,
            None,
        )
    }

    fn others_of(
        pairs: &[(&Contract, ContractTotals)],
    ) -> HashMap<Uuid, (Contract, ContractTotals)> {
        pairs
            .iter()
            .map(|(contract, totals)| (contract.id(), ((*contract).clone(), *totals)))
            .collect()
    }

    #[test]
    fn several_links_average_the_price_by_quantity_and_the_total_sums_each_link() {
        let kit = Kit::new();
        let sale = fixed_contract(&kit, ContractKind::Sale, 10_000, 6_500);
        let first = fixed_contract(&kit, ContractKind::Purchase, 100, 6_001);
        let second = fixed_contract(&kit, ContractKind::Purchase, 200, 6_000);
        let links = [
            ContractLink::new(kit.company_id, sale.id(), first.id(), sacks(100)).unwrap(),
            ContractLink::new(kit.company_id, sale.id(), second.id(), sacks(200)).unwrap(),
        ];
        let others = others_of(&[(&first, totals(sacks(100))), (&second, totals(sacks(200)))]);

        let figures = compute(&sale, &totals(sacks(300)), &links, &others);

        assert_eq!(figures.covered, sacks(300));
        assert_eq!(figures.uncovered, sacks(9_700));
        assert_eq!(figures.average_linked_price, Some(6_000));
        assert_eq!(figures.margin_per_sack, Some(500));
        assert_eq!(figures.margin_total, Some(49_900 + 100_000));
        assert!(!figures.margin_partial);
    }

    #[test]
    fn the_value_of_a_link_rounds_half_up_to_the_cent_in_grams() {
        let kit = Kit::new();
        let sale = fixed_contract(&kit, ContractKind::Sale, 10, 6_501);
        let purchase = fixed_contract(&kit, ContractKind::Purchase, 10, 6_500);
        let others = others_of(&[(&purchase, totals(30_000))]);

        for (grams, expected) in [(30_000, 1), (29_999, 0), (90_000, 2), (89_999, 1)] {
            let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), grams).unwrap();
            let figures = compute(&sale, &totals(grams), &[link], &others);

            assert_eq!(figures.margin_total, Some(expected), "{grams} g");
        }
    }

    #[test]
    fn a_sale_below_the_purchase_has_a_negative_margin_rounded_away_from_zero() {
        let kit = Kit::new();
        let sale = fixed_contract(&kit, ContractKind::Sale, 1_000, 6_000);
        let purchase = fixed_contract(&kit, ContractKind::Purchase, 1_000, 6_500);
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        let one_cent_more = fixed_contract(&kit, ContractKind::Purchase, 1_000, 6_001);
        let half_cent =
            ContractLink::new(kit.company_id, sale.id(), one_cent_more.id(), 30_000).unwrap();
        let others = others_of(&[
            (&purchase, totals(sacks(500))),
            (&one_cent_more, totals(30_000)),
        ]);

        let figures = compute(&sale, &totals(sacks(500)), &[link], &others);
        let rounding = compute(&sale, &totals(30_000), &[half_cent], &others);

        assert_eq!(figures.margin_per_sack, Some(-500));
        assert_eq!(figures.margin_total, Some(-250_000));
        assert_eq!(rounding.margin_per_sack, Some(-1));
        assert_eq!(rounding.margin_total, Some(-1));
    }

    #[test]
    fn a_purchase_to_be_fixed_partly_priced_gives_a_partial_margin_on_both_sides() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let sale = fixed_contract(&kit, ContractKind::Sale, 10_000, 6_500);
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        let purchase_totals = ContractTotals {
            delivered: sacks(200),
            fixed: sacks(200),
            priced_quantity: sacks(200),
            average_price: Some(6_100),
            covered: sacks(500),
            ..ContractTotals::default()
        };
        let others = others_of(&[(&purchase, purchase_totals), (&sale, totals(sacks(500)))]);

        let from_the_sale = compute(
            &sale,
            &totals(sacks(500)),
            std::slice::from_ref(&link),
            &others,
        );
        let from_the_purchase = compute(&purchase, &purchase_totals, &[link], &others);

        for figures in [from_the_sale, from_the_purchase] {
            assert_eq!(figures.margin_per_sack, Some(400));
            assert_eq!(figures.margin_total, Some(80_000));
            assert!(figures.margin_partial);
        }
        assert_eq!(from_the_purchase.effective_price, Some(6_100));
        assert_eq!(from_the_purchase.uncovered, 0);
        assert_eq!(from_the_sale.average_linked_price, Some(6_100));
    }

    #[test]
    fn with_both_sides_partly_priced_the_margin_uses_the_smaller_priced_share() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let sale = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let link =
            ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(1_000)).unwrap();
        let purchase_totals = ContractTotals {
            delivered: sacks(500),
            fixed: sacks(500),
            priced_quantity: sacks(500),
            average_price: Some(6_000),
            covered: sacks(1_000),
            ..ContractTotals::default()
        };
        let sale_totals = ContractTotals {
            fixed: sacks(300),
            fixation_average_price: Some(6_600),
            covered: sacks(1_000),
            ..ContractTotals::default()
        };
        let others = others_of(&[(&purchase, purchase_totals)]);

        let figures = compute(&sale, &sale_totals, &[link], &others);

        assert_eq!(figures.margin_per_sack, Some(600));
        assert_eq!(figures.margin_total, Some(180_000));
        assert!(figures.margin_partial);
    }

    #[test]
    fn a_link_to_a_contract_with_nothing_priced_leaves_the_margin_out_and_partial() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let sale = fixed_contract(&kit, ContractKind::Sale, 500, 6_500);
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        let others = others_of(&[(&purchase, totals(sacks(500)))]);

        let figures = compute(&sale, &totals(sacks(500)), &[link], &others);

        assert_eq!(figures.average_linked_price, None);
        assert_eq!(figures.margin_per_sack, None);
        assert_eq!(figures.margin_total, None);
        assert!(figures.margin_partial);
        assert_eq!(figures.covered, sacks(500));
    }

    #[test]
    fn a_priced_link_keeps_the_margin_when_another_link_is_not_priced_yet() {
        let kit = Kit::new();
        let sale = fixed_contract(&kit, ContractKind::Sale, 1_000, 6_500);
        let fixed = fixed_contract(&kit, ContractKind::Purchase, 100, 6_000);
        let to_fix = kit.contract(
            ContractKind::Purchase,
            100,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let links = [
            ContractLink::new(kit.company_id, sale.id(), fixed.id(), sacks(100)).unwrap(),
            ContractLink::new(kit.company_id, sale.id(), to_fix.id(), sacks(100)).unwrap(),
        ];
        let others = others_of(&[(&fixed, totals(sacks(100))), (&to_fix, totals(sacks(100)))]);

        let figures = compute(&sale, &totals(sacks(200)), &links, &others);

        assert_eq!(figures.average_linked_price, Some(6_000));
        assert_eq!(figures.margin_per_sack, Some(500));
        assert_eq!(figures.margin_total, Some(50_000));
        assert!(figures.margin_partial);
    }

    #[test]
    fn a_sale_contract_to_be_fixed_counts_the_delivered_grams_no_fixation_priced() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let sale_totals = ContractTotals {
            delivered: sacks(600),
            fixed: sacks(400),
            fixation_average_price: Some(13_000),
            unpriced_delivered: sacks(200),
            ..ContractTotals::default()
        };

        let figures = compute(&sale, &sale_totals, &[], &HashMap::new());

        assert_eq!(figures.delivered, sacks(600));
        assert_eq!(figures.fixed, sacks(400));
        assert_eq!(figures.unpriced_delivered, Some(sacks(200)));
        assert_eq!(figures.effective_price, Some(13_000));
        assert_eq!(figures.margin_per_sack, None);
        assert!(!figures.margin_partial);
    }

    #[test]
    fn absurdly_large_quantities_do_not_overflow_the_margin() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            1,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let purchase = fixed_contract(&kit, ContractKind::Purchase, 1, 100);
        let huge = i64::MAX / 2;
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), huge).unwrap();
        let sale_totals = ContractTotals {
            fixed: huge - 1,
            fixation_average_price: Some(i64::MAX / 4),
            covered: huge,
            ..ContractTotals::default()
        };
        let others = others_of(&[(&purchase, totals(huge))]);

        let figures = compute(&sale, &sale_totals, &[link], &others);

        assert!(figures.margin_partial);
    }

    #[test]
    fn a_margin_total_too_large_to_compute_is_left_out() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            1,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let purchase = fixed_contract(&kit, ContractKind::Purchase, 1, 100);
        let huge = i64::MAX / 2;
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), huge).unwrap();
        let sale_totals = ContractTotals {
            fixed: huge - 1,
            fixation_average_price: Some(i64::MAX / 4),
            covered: huge,
            ..ContractTotals::default()
        };
        let others = others_of(&[(&purchase, totals(huge))]);

        let figures = compute(&sale, &sale_totals, &[link], &others);

        assert_eq!(figures.margin_per_sack, Some(i64::MAX / 4 - 100));
        assert_eq!(figures.margin_total, None);
    }

    #[test]
    fn a_contract_without_links_has_no_margin() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        let figures = compute(&sale, &ContractTotals::default(), &[], &HashMap::new());

        assert_eq!(figures.uncovered, sacks(100));
        assert_eq!(figures.margin_per_sack, None);
        assert!(!figures.margin_partial);
        assert_eq!(figures.unpriced_delivered, None);
        assert_eq!(figures.effective_price, Some(6_500));
    }
}
