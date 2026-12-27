use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::application::ports::product_catalog::Product;
use crate::enterprise::entities::card::Card;
use crate::enterprise::value_objects::card_field::CARDS;
use crate::enterprise::value_objects::formula::{
    HarvestChoice, MetricLeaf, SeasonChoice, StockOwner, invalid,
};
use crate::enterprise::value_objects::metric::Metric;

pub const MAX_SOURCE_CALLS: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum HarvestSlot {
    Fixed(Uuid),
    Current(String, SeasonChoice),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Need {
    Products,
    Harvests,
    HarvestsInProgress(String),
    AccountBalance(Option<Uuid>),
    CardsOwed,
    Titles(Option<NaiveDate>),
    OpenContracts,
    UnsignedContracts,
    Positions,
    Shareholders,
    ThirdPartyGrain,
    ReceivingCapacity,
    BoardPrices,
    Stock(Option<HarvestSlot>, StockOwner),
    NegativeBalances,
}

pub fn most_source_calls<'a>(
    cards: impl IntoIterator<Item = &'a Card>,
    products: &HashMap<Uuid, Product>,
) -> usize {
    let mut needs = HashSet::new();
    for leaf in cards.into_iter().flat_map(|card| card.formula().metrics()) {
        add(&mut needs, &leaf, products);
    }
    needs.len()
}

pub fn check_source_calls<'a>(
    cards: impl IntoIterator<Item = &'a Card>,
    products: &HashMap<Uuid, Product>,
) -> Result<(), DomainError> {
    if most_source_calls(cards, products) > MAX_SOURCE_CALLS {
        return Err(invalid(
            CARDS,
            "O dashboard tem dados demais para calcular de uma vez. Remova alguns cards.",
        ));
    }
    Ok(())
}

fn add(needs: &mut HashSet<Need>, leaf: &MetricLeaf, products: &HashMap<Uuid, Product>) {
    let params = leaf.params();
    let product = params.product_id.map(|id| {
        needs.insert(Need::Products);
        products.get(&id)
    });
    if let Some(HarvestChoice::Fixed(_)) = params.harvest {
        needs.insert(Need::Harvests);
    }
    if product == Some(None) {
        return;
    }
    let slots = harvest_slots(needs, leaf, product.flatten());
    match leaf.metric() {
        Metric::AccountBalance => {
            needs.insert(Need::AccountBalance(params.account_id));
        }
        Metric::CardsOwed => {
            needs.insert(Need::CardsOwed);
        }
        Metric::ReceivableOpen
        | Metric::PayableOpen
        | Metric::ReceivableOverdue
        | Metric::PayableOverdue => {
            needs.insert(Need::Titles(params.due_until));
        }
        Metric::UnsignedContracts => {
            needs.insert(Need::UnsignedContracts);
        }
        Metric::NegativeCount => {
            needs.insert(Need::NegativeBalances);
        }
        Metric::ReceivingCapacity => {
            needs.insert(Need::ThirdPartyGrain);
            needs.insert(Need::ReceivingCapacity);
        }
        Metric::BoardPrice => {
            needs.insert(Need::BoardPrices);
        }
        Metric::Stock => {
            let owner = params.owner.unwrap_or(StockOwner::Company);
            if owner == StockOwner::ThirdParties {
                needs.insert(Need::Shareholders);
            }
            if slots.is_empty() {
                needs.insert(Need::Stock(None, owner));
            }
            needs.extend(slots.into_iter().map(|slot| Need::Stock(Some(slot), owner)));
        }
        Metric::ContractsToDeliver | Metric::ContractsToReceive => {
            needs.insert(Need::OpenContracts);
        }
        Metric::PositionUncovered => {
            needs.insert(Need::OpenContracts);
            needs.extend(
                slots
                    .into_iter()
                    .map(|slot| Need::Stock(Some(slot), StockOwner::Company)),
            );
        }
        Metric::PositionBought
        | Metric::PositionSold
        | Metric::AveragePurchasePrice
        | Metric::AverageSalePrice => {
            needs.insert(Need::Positions);
        }
        Metric::MoneyIn
        | Metric::MoneyOut
        | Metric::ExpensesWithoutPersonnel
        | Metric::ExpensesWithPersonnel
        | Metric::CategoryAmount
        | Metric::GrainBought
        | Metric::GrainSold
        | Metric::GrainBoughtValue
        | Metric::GrainSoldValue
        | Metric::MonthPurchasePrice
        | Metric::MonthSalePrice => {}
    }
}

fn harvest_slots(
    needs: &mut HashSet<Need>,
    leaf: &MetricLeaf,
    product: Option<&Product>,
) -> Vec<HarvestSlot> {
    let Some(crop) = product.and_then(|product| product.crop.as_ref()) else {
        return Vec::new();
    };
    if let Some(HarvestChoice::Fixed(id)) = leaf.params().harvest {
        return vec![HarvestSlot::Fixed(id)];
    }
    if !leaf.reads_current_harvest() {
        return Vec::new();
    }
    needs.insert(Need::HarvestsInProgress(crop.clone()));
    match leaf.params().season {
        Some(season) => vec![HarvestSlot::Current(crop.clone(), season)],
        None => SeasonChoice::ALL
            .into_iter()
            .map(|season| HarvestSlot::Current(crop.clone(), season))
            .collect(),
    }
}
