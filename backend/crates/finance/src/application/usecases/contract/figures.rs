use std::collections::HashMap;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::contract_repository::{
    ContractAdvanceLine, ContractTotals, RemovalNote,
};
use crate::application::usecases::Repositories;
use crate::application::usecases::barter::{BarterView, barter_views};
use crate::application::usecases::contract_advance::{BillToDeduct, sees_advances};
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::commission::Commission;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_attachment::ContractAttachment;
use crate::enterprise::entities::contract_link::ContractLink;
use crate::enterprise::entities::partner_contract::Stamp;
use crate::enterprise::entities::quality_standard::QualityItems;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, round_div};
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContractFigures {
    pub delivered: i64,
    pub missing: Option<i64>,
    /// Cents, only of a contract by value: this one and `missing_value`.
    pub delivered_value: Option<i64>,
    pub missing_value: Option<i64>,
    pub complete: bool,
    pub over_delivered: bool,
    pub fixed: i64,
    pub covered: i64,
    pub uncovered: Option<i64>,
    pub effective_price: Option<i64>,
    pub unpriced_delivered: Option<i64>,
    pub average_linked_price: Option<i64>,
    pub margin_per_sack: Option<i64>,
    pub margin_total: Option<i64>,
    pub margin_partial: bool,
    pub commission_per_sack: Option<i64>,
    pub margin_after_commission_per_sack: Option<i64>,
    pub margin_after_commission_total: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerageOwed {
    pub commissions_total: i64,
    pub payable: Option<Title>,
    /// The payable's live "Não cobrar" sum, for its status (#140 W-8 (a)).
    pub payable_not_charged: i64,
    /// What a reversal took off the payable, for its status too.
    pub payable_reversed: i64,
    /// What a live encontro settled of the payable.
    pub payable_encontro: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractView {
    pub contract: Contract,
    pub figures: ContractFigures,
    pub brokerage: Option<Brokerage>,
    pub owed: Option<BrokerageOwed>,
    /// The live account of what was charged at the closing (#148), only for who reads titles.
    pub shortfall_title_id: Option<Uuid>,
    /// Stops the warning of what is missing only; no figure changes. Absent once nothing is
    /// missing, or more is missing than was accepted.
    pub tolerated: Option<Stamp>,
    /// Hundredths of a percent of the contract that may be missing without a warning.
    pub tolerance_percent: Option<i32>,
    pub within_tolerance: bool,
    pub quality_items: QualityItems,
    pub barter: Option<BarterView>,
    pub attachments: Vec<ContractAttachment>,
    /// Only for who reads contracts and titles.
    pub advances: Option<Vec<ContractAdvanceLine>>,
    /// The bills to deduct them from; only in the contract's own page, while the advances are on.
    pub open_bills: Option<Vec<BillToDeduct>>,
    /// Only of a removed contract.
    pub removal: Option<RemovalNote>,
}

impl ContractView {
    pub fn signed(&self) -> bool {
        self.attachments
            .iter()
            .any(|attachment| !attachment.is_removed())
    }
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
            (Pricing::ToBeFixed, ContractKind::Purchase) | (Pricing::BoardPrice, _) => Self {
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
    let progress = contract.progress(totals.delivered, totals.delivered_value);
    ContractFigures {
        delivered: totals.delivered,
        missing: contract.missing(totals.delivered),
        delivered_value: contract.agreed_value().map(|_| totals.delivered_value),
        missing_value: contract.missing_value(totals.delivered_value),
        complete: progress.is_ge(),
        over_delivered: progress.is_gt(),
        fixed: totals.fixed,
        covered: totals.covered,
        uncovered: contract
            .quantity()
            .map(|quantity| quantity - totals.covered),
        effective_price: own.price,
        unpriced_delivered: (contract.agreed_value().is_some()
            || contract.kind() == ContractKind::Sale && contract.pricing().is_to_be_fixed())
        .then_some(totals.unpriced_delivered),
        average_linked_price,
        margin_per_sack,
        margin_total: margin_per_sack
            .and(margin_total)
            .and_then(|total| i64::try_from(total).ok()),
        margin_partial: partial,
        ..ContractFigures::default()
    }
}

pub fn with_commission(
    mut figures: ContractFigures,
    contract: &Contract,
    totals: &ContractTotals,
    links: &[ContractLink],
    others: &HashMap<Uuid, (Contract, ContractTotals)>,
    brokerages: &HashMap<Uuid, Brokerage>,
) -> ContractFigures {
    let own = Side::of(contract, totals);
    let own_quantity = contract.quantity().unwrap_or(0);
    let own_rate = brokerages.get(&contract.id()).map(Brokerage::rate);
    figures.commission_per_sack = own_rate.and_then(|rate| rate.per_sack(own.price, own_quantity));
    let (Some(margin_total), Some(own_price)) = (figures.margin_total, own.price) else {
        return figures;
    };
    let mut linked: i128 = 0;
    let mut shares: Option<i128> = Some(0);
    for link in links.iter().filter(|link| link.touches(contract.id())) {
        let Some((other_contract, other_totals)) = others.get(&link.other_side(contract.id()))
        else {
            continue;
        };
        let other = Side::of(other_contract, other_totals);
        if other.price.is_none() {
            continue;
        }
        linked += i128::from(link.quantity());
        let own_share = own_rate.map_or(Some(0), |rate| {
            rate.share(link.quantity(), Some(own_price), own_quantity)
        });
        let other_share = brokerages
            .get(&other_contract.id())
            .map_or(Some(0), |brokerage| {
                brokerage.rate().share(
                    link.quantity(),
                    other.price,
                    other_contract.quantity().unwrap_or(0),
                )
            });
        shares = shares.and_then(|total| total.checked_add(own_share?)?.checked_add(other_share?));
    }
    let Some(after) = shares
        .and_then(|shares| i128::from(margin_total).checked_sub(shares))
        .and_then(|after| i64::try_from(after).ok())
    else {
        return figures;
    };
    figures.margin_after_commission_total = Some(after);
    figures.margin_after_commission_per_sack = (linked > 0)
        .then(|| round_div(i128::from(after) * GRAMS_PER_SACK, linked))
        .and_then(|per_sack| i64::try_from(per_sack).ok());
    figures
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
    let mut tolerances = repositories.contracts.tolerances(company_id, &ids).await?;
    let mut percents = repositories
        .contracts
        .tolerance_percents(company_id, &ids)
        .await?;
    let removed: Vec<Uuid> = contracts
        .iter()
        .filter(|contract| contract.is_removed())
        .map(Contract::id)
        .collect();
    let mut removals = if removed.is_empty() {
        HashMap::new()
    } else {
        repositories
            .contracts
            .removal_notes(company_id, &removed)
            .await?
    };
    let mut barters = barter_views(repositories, &contracts).await?;
    let mut attachments: HashMap<Uuid, Vec<ContractAttachment>> = HashMap::new();
    for attachment in repositories
        .contract_attachments
        .of_contracts(company_id, &ids)
        .await?
    {
        attachments
            .entry(attachment.contract_id())
            .or_default()
            .push(attachment);
    }
    let mut brokerage_ids = ids.clone();
    brokerage_ids.extend(other_ids.iter().copied());
    let brokerages: HashMap<Uuid, Brokerage> = repositories
        .brokerages
        .current_of(company_id, &brokerage_ids)
        .await?
        .into_iter()
        .map(|brokerage| (brokerage.contract_id(), brokerage))
        .collect();
    Ok(contracts
        .into_iter()
        .map(|contract| {
            let own_totals = totals.get(&contract.id()).copied().unwrap_or_default();
            let figures = with_commission(
                compute(&contract, &own_totals, &links, &others),
                &contract,
                &own_totals,
                &links,
                &others,
                &brokerages,
            );
            let quality_items = qualities.remove(&contract.id()).unwrap_or_default();
            let tolerance_percent = percents.remove(&contract.id());
            ContractView {
                tolerance_percent,
                within_tolerance: within(&contract, &figures, tolerance_percent),
                brokerage: brokerages.get(&contract.id()).cloned(),
                barter: barters.remove(&contract.id()),
                attachments: attachments.remove(&contract.id()).unwrap_or_default(),
                removal: removals.remove(&contract.id()),
                advances: None,
                open_bills: None,
                owed: None,
                shortfall_title_id: None,
                tolerated: tolerances
                    .remove(&contract.id())
                    .filter(|(_, accepted)| {
                        let short = figures.missing.or(figures.missing_value).unwrap_or(0);
                        short > 0 && short <= *accepted
                    })
                    .map(|(stamp, _)| stamp),
                contract,
                figures,
                quality_items,
            }
        })
        .collect())
}

/// What was typed in the advances is for a person on the screen.
async fn find_advances(
    repositories: &Repositories,
    actor: &Actor,
    views: &mut [ContractView],
) -> Result<(), UseCaseError> {
    if !sees_advances(actor) {
        return Ok(());
    }
    let on_screen = actor.user_id().is_some() && actor.caller().assistant_connection_id().is_none();
    let ids: Vec<Uuid> = views.iter().map(|view| view.contract.id()).collect();
    let mut advances: HashMap<Uuid, Vec<ContractAdvanceLine>> = HashMap::new();
    for mut line in repositories
        .contracts
        .advances(actor.company_id(), &ids)
        .await?
    {
        if !on_screen {
            line.hide_texts();
        }
        advances
            .entry(line.advance.contract_id)
            .or_default()
            .push(line);
    }
    for view in views.iter_mut() {
        view.advances = Some(advances.remove(&view.contract.id()).unwrap_or_default());
    }
    Ok(())
}

async fn find_shortfall_titles(
    repositories: &Repositories,
    actor: &Actor,
    views: &mut [ContractView],
) -> Result<(), UseCaseError> {
    let origins: Vec<TitleOrigin> = views
        .iter()
        .filter(|view| view.contract.shortfall().is_some())
        .map(|view| TitleOrigin::ContractShortfall(view.contract.id()))
        .collect();
    if origins.is_empty() || !actor.has("title:read") {
        return Ok(());
    }
    let titles = repositories
        .titles
        .by_origins(actor.company_id(), &origins)
        .await?;
    for view in views.iter_mut() {
        let origin = TitleOrigin::ContractShortfall(view.contract.id());
        view.shortfall_title_id = titles
            .iter()
            .find(|title| title.origin() == origin)
            .map(Title::id);
    }
    Ok(())
}

/// What the contracts left to pay or to receive that the caller may see: the broker's part, the
/// account of the difference, and the advances.
pub async fn owe(
    repositories: &Repositories,
    actor: &Actor,
    views: &mut [ContractView],
) -> Result<(), UseCaseError> {
    find_shortfall_titles(repositories, actor, views).await?;
    find_advances(repositories, actor, views).await?;
    if !actor.has("commission:read") {
        return Ok(());
    }
    let ids: Vec<Uuid> = views
        .iter()
        .filter_map(|view| view.brokerage.as_ref().map(Brokerage::id))
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let commissions = repositories
        .commissions
        .of_brokerages(actor.company_id(), &ids)
        .await?;
    let origins: Vec<TitleOrigin> = ids.iter().copied().map(TitleOrigin::Brokerage).collect();
    let payables = repositories
        .titles
        .by_origins(actor.company_id(), &origins)
        .await?;
    let payable_ids: Vec<Uuid> = payables.iter().map(Title::id).collect();
    let shares = repositories
        .settlements
        .not_charged_shares(actor.company_id(), &payable_ids)
        .await?;
    for view in views.iter_mut() {
        let Some(brokerage) = &view.brokerage else {
            continue;
        };
        let (payable_not_charged, payable_reversed, payable_encontro) = shares
            .iter()
            .filter(|share| {
                payables.iter().any(|title| {
                    title.id() == share.title_id
                        && title.origin() == TitleOrigin::Brokerage(brokerage.id())
                })
            })
            .fold((0, 0, 0), |(not_charged, reversed, encontro), share| {
                (
                    not_charged + share.amount,
                    reversed + share.reversed,
                    encontro + share.encontro,
                )
            });
        view.owed = Some(BrokerageOwed {
            commissions_total: commissions
                .iter()
                .filter(|commission| commission.brokerage_id() == brokerage.id())
                .map(Commission::counted)
                .sum(),
            payable: payables
                .iter()
                .find(|title| title.origin() == TitleOrigin::Brokerage(brokerage.id()))
                .cloned(),
            payable_not_charged,
            payable_reversed,
            payable_encontro,
        });
    }
    Ok(())
}

/// Whether what is missing fits in the contract's tolerated percentage.
fn within(contract: &Contract, figures: &ContractFigures, percent: Option<i32>) -> bool {
    let (short, agreed) = match (figures.missing, contract.quantity()) {
        (Some(short), Some(quantity)) => (short, quantity),
        _ => (
            figures.missing_value.unwrap_or(0),
            contract.agreed_value().unwrap_or(0),
        ),
    };
    percent.is_some_and(|percent| {
        short > 0 && i128::from(short) * 10_000 <= i128::from(agreed) * i128::from(percent)
    })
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
    use crate::enterprise::entities::brokerage::BrokerageTerms;
    use crate::enterprise::value_objects::commission_rate::CommissionRate;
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
        assert_eq!(sale_figures.uncovered, Some(sacks(9_500)));
        assert_eq!(sale_figures.average_linked_price, Some(6_000));
        assert_eq!(sale_figures.margin_per_sack, Some(500));
        assert_eq!(sale_figures.margin_total, Some(250_000));
        assert!(!sale_figures.margin_partial);
        assert_eq!(purchase_figures.uncovered, Some(0));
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

    #[test]
    fn a_contract_without_a_quantity_has_no_figure_that_needs_one() {
        let kit = Kit::new();
        let contract = fixed_contract(&kit, ContractKind::Sale, 1_000, 6_500).by_value(10_000_000);
        let delivered = ContractTotals {
            delivered: sacks(300),
            delivered_value: 3_600_000,
            unpriced_delivered: sacks(150),
            ..ContractTotals::default()
        };
        let commission = |rate: CommissionRate| {
            let brokerage = Brokerage::new(
                kit.company_id,
                contract.id(),
                BrokerageTerms {
                    broker_id: kit.producer,
                    rate,
                    due_on: None,
                    on_net: false,
                },
            );
            with_commission(
                compute(&contract, &delivered, &[], &HashMap::new()),
                &contract,
                &delivered,
                &[],
                &HashMap::new(),
                &HashMap::from([(contract.id(), brokerage)]),
            )
            .commission_per_sack
        };

        let figures = compute(&contract, &delivered, &[], &HashMap::new());

        assert_eq!(figures.delivered, sacks(300));
        assert_eq!((figures.missing, figures.uncovered), (None, None));
        assert!(!figures.complete && !figures.over_delivered);
        assert_eq!(figures.delivered_value, Some(3_600_000));
        assert_eq!(figures.missing_value, Some(6_400_000));
        assert_eq!(figures.unpriced_delivered, Some(sacks(150)));
        assert_eq!(commission(CommissionRate::PerSack(10)), Some(10));
        assert_eq!(commission(CommissionRate::Fixed(50_000)), None);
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
        assert_eq!(figures.uncovered, Some(sacks(9_700)));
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
        assert_eq!(from_the_purchase.uncovered, Some(0));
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

        assert_eq!(figures.uncovered, Some(sacks(100)));
        assert_eq!(figures.margin_per_sack, None);
        assert!(!figures.margin_partial);
        assert_eq!(figures.unpriced_delivered, None);
        assert_eq!(figures.effective_price, Some(6_500));
    }

    fn broker_of(
        kit: &Kit,
        contract: &Contract,
        rate: crate::enterprise::value_objects::commission_rate::CommissionRate,
    ) -> (Uuid, Brokerage) {
        use crate::enterprise::entities::brokerage::BrokerageTerms;

        (
            contract.id(),
            Brokerage::new(
                kit.company_id,
                contract.id(),
                BrokerageTerms {
                    broker_id: kit.broker,
                    rate,
                    due_on: None,
                    on_net: false,
                },
            ),
        )
    }

    #[test]
    fn the_margin_after_the_commission_takes_off_both_sides_shares() {
        use crate::enterprise::value_objects::commission_rate::CommissionRate;

        let kit = Kit::new();
        let sale = fixed_contract(&kit, ContractKind::Sale, 1_000, 6_500);
        let purchase = fixed_contract(&kit, ContractKind::Purchase, 500, 6_000);
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        let others = others_of(&[(&purchase, totals(sacks(500)))]);
        let brokerages = HashMap::from([
            broker_of(&kit, &sale, CommissionRate::Percentage(50)),
            broker_of(&kit, &purchase, CommissionRate::Fixed(50_000)),
        ]);
        let own = totals(sacks(500));

        let figures = with_commission(
            compute(&sale, &own, std::slice::from_ref(&link), &others),
            &sale,
            &own,
            &[link],
            &others,
            &brokerages,
        );

        assert_eq!(figures.margin_total, Some(250_000));
        assert_eq!(figures.commission_per_sack, Some(33));
        assert_eq!(figures.margin_after_commission_total, Some(183_750));
        assert_eq!(figures.margin_after_commission_per_sack, Some(368));
    }

    #[test]
    fn a_fixed_amount_is_shared_by_the_linked_part_of_the_contract() {
        use crate::enterprise::value_objects::commission_rate::CommissionRate;

        let kit = Kit::new();
        let sale = fixed_contract(&kit, ContractKind::Sale, 1_000, 6_500);
        let purchase = fixed_contract(&kit, ContractKind::Purchase, 1_000, 6_000);
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(250)).unwrap();
        let others = others_of(&[(&purchase, totals(sacks(250)))]);
        let brokerages = HashMap::from([broker_of(&kit, &sale, CommissionRate::Fixed(60_000))]);
        let own = totals(sacks(250));

        let figures = with_commission(
            compute(&sale, &own, std::slice::from_ref(&link), &others),
            &sale,
            &own,
            &[link],
            &others,
            &brokerages,
        );

        assert_eq!(figures.commission_per_sack, Some(60));
        assert_eq!(figures.margin_total, Some(125_000));
        assert_eq!(figures.margin_after_commission_total, Some(110_000));
        assert_eq!(figures.margin_after_commission_per_sack, Some(440));
    }

    #[test]
    fn without_a_margin_there_is_no_margin_after_the_commission() {
        use crate::enterprise::value_objects::commission_rate::CommissionRate;

        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let purchase = fixed_contract(&kit, ContractKind::Purchase, 500, 6_000);
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        let others = others_of(&[(&purchase, totals(sacks(500)))]);
        let brokerages = HashMap::from([broker_of(&kit, &sale, CommissionRate::Percentage(50))]);
        let own = totals(sacks(500));

        let figures = with_commission(
            compute(&sale, &own, std::slice::from_ref(&link), &others),
            &sale,
            &own,
            &[link],
            &others,
            &brokerages,
        );

        assert_eq!(figures.margin_total, None);
        assert_eq!(figures.commission_per_sack, None);
        assert_eq!(figures.margin_after_commission_total, None);
        assert_eq!(figures.margin_after_commission_per_sack, None);
    }
}
