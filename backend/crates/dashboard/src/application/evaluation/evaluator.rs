#![deny(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::collections::{BTreeSet, HashMap};

use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::card_value::{CardState, CardValue, Failure, HarvestLine, Shown, Unavailable};
use super::reader::SourceReader;
use crate::application::catalog::reads_payroll;
use crate::application::ports::finance_figures::Traded;
use crate::application::ports::harvest_calendar::Harvest;
use crate::application::ports::product_catalog::{Product, ProductMeasure};
use crate::enterprise::entities::card::Card;
use crate::enterprise::entities::references::{Board, References};
use crate::enterprise::value_objects::amount::{Amount, ArithmeticError};
use crate::enterprise::value_objects::formula::{
    HarvestChoice, MetricLeaf, QuantityUnit, SeasonChoice, StockOwner,
};
use crate::enterprise::value_objects::metric::{Metric, Param};
use crate::enterprise::value_objects::unit::{ResultUnit, Unit};

const CENTS: i128 = 100;
const GRAMS_PER_KILOGRAM: i128 = 1_000;
pub const GRAMS_PER_SACK: i128 = 60_000;
const GRAMS_PER_TON: i128 = 1_000_000;
const MILLILITERS_PER_LITER: i128 = 1_000;

#[derive(Debug, Clone)]
struct HarvestReading {
    harvest: Harvest,
    amount: Amount,
}

#[derive(Debug, Clone)]
enum Reading {
    One {
        amount: Amount,
        current: Option<Harvest>,
    },
    Lines(Vec<HarvestReading>),
}

pub(super) enum Selection {
    NoHarvest,
    Fixed(Uuid),
    Current(Harvest),
    InProgress(Vec<Harvest>),
}

impl From<Failure> for CardState {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

/// The values of the cards `ids` of the board, each with the formulas of the cards it uses in its
/// own.
pub async fn evaluate(
    reader: &mut SourceReader,
    actor: &Actor,
    kind: CompanyKind,
    ids: &[Uuid],
    board: &Board,
) -> Vec<CardValue> {
    reader.set_reads_payroll(reads_payroll(actor));
    let structure = References::new(board, &|_| false);
    let product_ids: BTreeSet<Uuid> = ids
        .iter()
        .filter(|id| without_permission(actor, &structure, **id).is_none())
        .filter_map(|id| structure.resolve(*id).ok())
        .flat_map(|card| card.formula().metrics())
        .filter(|leaf| leaf.metric().served_to(kind))
        .filter_map(|leaf| leaf.params().product_id)
        .collect();
    reader
        .load_products(product_ids.into_iter().collect())
        .await;
    let cards: Vec<Result<Card, Box<CardValue>>> = {
        let references = References::new(board, &|card| {
            reader
                .products()
                .is_ok_and(|products| has_several_values(card, products))
        });
        ids.iter()
            .map(|id| match without_permission(actor, &references, *id) {
                Some(hidden) => Err(Box::new(hidden)),
                None => references.resolve(*id).map_err(|problem| {
                    Box::new(CardValue {
                        id: *id,
                        state: problem.into(),
                        harvests: Vec::new(),
                        payroll_hidden: false,
                        by_value_left_out: false,
                    })
                }),
            })
            .collect()
    };
    let leaves: Vec<MetricLeaf> = cards
        .iter()
        .flatten()
        .flat_map(|card| card.formula().metrics())
        .filter(|leaf| leaf.metric().served_to(kind))
        .collect();
    let harvest_ids: BTreeSet<Uuid> = leaves
        .iter()
        .filter_map(|leaf| match leaf.params().harvest {
            Some(HarvestChoice::Fixed(id)) => Some(id),
            _ => None,
        })
        .collect();
    reader
        .load_harvests(harvest_ids.into_iter().collect())
        .await;
    let crops: BTreeSet<String> = leaves
        .iter()
        .filter(|leaf| leaf.metric().only_by_harvest() && leaf.reads_current_harvest())
        .filter_map(|leaf| leaf.params().product_id)
        .filter_map(|id| reader.products().ok()?.get(&id)?.crop.clone())
        .collect();
    reader.load_harvests_in_progress(crops).await;

    let mut values = Vec::with_capacity(cards.len());
    for card in cards {
        values.push(match card {
            Ok(card) => card_value(reader, kind, &card).await,
            Err(answered) => *answered,
        });
    }
    values
}

/// The answer to a card that needs, by itself or through the cards it uses, a figure the member
/// cannot read.
pub fn without_permission(actor: &Actor, references: &References, id: Uuid) -> Option<CardValue> {
    let is_hidden = |leaf: &MetricLeaf| !leaf.metric().readable_by(actor);
    references
        .metrics(id)
        .iter()
        .any(is_hidden)
        .then(|| CardValue {
            id,
            state: CardState::NoPermission,
            harvests: Vec::new(),
            payroll_hidden: false,
            by_value_left_out: false,
        })
}

/// Whether the card answers a line per harvest in progress, and not one value.
pub fn has_several_values(card: &Card, products: &HashMap<Uuid, Product>) -> bool {
    card.formula().single_metric().is_some_and(|leaf| {
        let product = leaf.params().product_id.and_then(|id| products.get(&id));
        leaf.reads_current_harvest()
            && leaf.params().season.is_none()
            && product.is_some_and(|product| product.crop.is_some())
    })
}

pub fn leaf_unit(leaf: &MetricLeaf, products: &HashMap<Uuid, Product>) -> Option<Unit> {
    let product = match leaf.params().product_id {
        Some(id) => Some(products.get(&id)?),
        None => None,
    };
    Some(match leaf.metric() {
        Metric::AccountBalance
        | Metric::CardsOwed
        | Metric::InterestPaid
        | Metric::InterestReceived
        | Metric::DiscountObtained
        | Metric::DiscountGiven
        | Metric::ReceivableOpen
        | Metric::PayableOpen
        | Metric::ReceivableOverdue
        | Metric::PayableOverdue => Unit::Brl,
        Metric::NegativeCount | Metric::UnsignedContracts => Unit::Count,
        Metric::AveragePurchasePrice | Metric::AverageSalePrice | Metric::BoardPrice => {
            Unit::BrlPerSack
        }
        Metric::ContractsToDeliver
        | Metric::ContractsToReceive
        | Metric::PositionBought
        | Metric::PositionSold
        | Metric::PositionUncovered => Unit::Sack,
        Metric::ReceivingCapacity => product.map_or(Unit::Brl, |_| Unit::Sack),
        Metric::Stock => match product {
            Some(product) if product.crop.is_none() => Unit::Product(product.id),
            _ => leaf.params().unit.map_or(Unit::Sack, Unit::from),
        },
    })
}

async fn card_value(reader: &mut SourceReader, kind: CompanyKind, card: &Card) -> CardValue {
    let leaves = card.formula().metrics();
    let payroll_hidden =
        !reader.reads_payroll() && leaves.iter().any(|leaf| leaf.metric().counts_payroll());
    let answer = |state, harvests, by_value_left_out| CardValue {
        id: card.id(),
        state,
        harvests,
        payroll_hidden,
        by_value_left_out,
    };

    let single = card.formula().single_metric().is_some();
    let mut readings: HashMap<MetricLeaf, Reading> = HashMap::new();
    let mut problem: Option<CardState> = None;
    let mut by_value_left_out = false;
    for leaf in leaves.iter().copied() {
        if readings.contains_key(&leaf) {
            continue;
        }
        match read(reader, kind, &leaf, single).await {
            Ok(reading) => {
                by_value_left_out |= leaves_by_value_out(reader, &leaf, &reading).await;
                readings.insert(leaf, reading);
            }
            Err(found) => {
                let first = problem
                    .as_ref()
                    .is_none_or(|known| precedence(&found) < precedence(known));
                if first {
                    problem = Some(found);
                }
            }
        }
    }
    if let Some(problem) = problem {
        return answer(problem, Vec::new(), false);
    }

    let harvests = harvests_used(&leaves, &readings);
    let result = card.formula().unit(&|leaf| {
        reader
            .products()
            .ok()
            .and_then(|products| leaf_unit(leaf, products))
            .unwrap_or(Unit::None)
    });
    let state =
        shown(card, &readings, &result).map_or_else(CardState::from, |shown| CardState::Ok {
            shown,
            unit: result.unit,
            mixed_units: result.mixed,
        });
    answer(state, harvests, by_value_left_out)
}

/// Whether the figure leaves out an open contract by value.
async fn leaves_by_value_out(
    reader: &mut SourceReader,
    leaf: &MetricLeaf,
    reading: &Reading,
) -> bool {
    let (delivers, receives) = match leaf.metric() {
        Metric::ContractsToDeliver => (true, false),
        Metric::ContractsToReceive => (false, true),
        Metric::PositionUncovered => (true, true),
        _ => return false,
    };
    let harvest_ids: Vec<Uuid> = match (reading, leaf.params().harvest) {
        (Reading::Lines(lines), _) => lines.iter().map(|line| line.harvest.id).collect(),
        (_, Some(HarvestChoice::Fixed(id))) => vec![id],
        (Reading::One { current, .. }, _) => current.iter().map(|harvest| harvest.id).collect(),
    };
    let product_id = leaf.params().product_id.unwrap_or_default();
    for harvest_id in harvest_ids {
        let left_out = reader
            .open_contracts(harvest_id)
            .await
            .is_ok_and(|contracts| {
                contracts.get(&product_id).is_some_and(|open| {
                    (delivers && open.to_deliver_by_value) || (receives && open.to_receive_by_value)
                })
            });
        if left_out {
            return true;
        }
    }
    false
}

fn precedence(state: &CardState) -> u8 {
    match state {
        CardState::NoPermission => 0,
        CardState::Unavailable(_) => 1,
        CardState::Failed(_) => 2,
        CardState::NoCurrentHarvest => 3,
        CardState::DivisionByZero | CardState::TooLarge => 4,
        CardState::Ok { .. } => 5,
    }
}

fn harvests_used(leaves: &[MetricLeaf], readings: &HashMap<MetricLeaf, Reading>) -> Vec<Harvest> {
    let mut used: Vec<Harvest> = Vec::new();
    let read = leaves.iter().filter_map(|leaf| readings.get(leaf));
    for harvest in read.flat_map(|reading| match reading {
        Reading::One { current, .. } => current.iter().collect::<Vec<_>>(),
        Reading::Lines(lines) => lines.iter().map(|line| &line.harvest).collect(),
    }) {
        if !used.iter().any(|known| known.id == harvest.id) {
            used.push(harvest.clone());
        }
    }
    used
}

fn shown(
    card: &Card,
    readings: &HashMap<MetricLeaf, Reading>,
    result: &ResultUnit,
) -> Result<Shown, ArithmeticError> {
    if let Some(Reading::Lines(lines)) = card
        .formula()
        .single_metric()
        .and_then(|leaf| readings.get(&leaf))
    {
        return lines
            .iter()
            .map(|line| {
                Ok(HarvestLine {
                    harvest: line.harvest.clone(),
                    value: card.format().shown(line.amount, result.unit)?,
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Shown::Lines);
    }
    let amount = card
        .formula()
        .amount(&|leaf: &MetricLeaf| match readings.get(leaf) {
            Some(Reading::One { amount, .. }) => Ok(*amount),
            _ => Err(ArithmeticError::TooLarge),
        })?;
    card.format().shown(amount, result.unit).map(Shown::Value)
}

async fn read(
    reader: &mut SourceReader,
    kind: CompanyKind,
    leaf: &MetricLeaf,
    single: bool,
) -> Result<Reading, CardState> {
    if !leaf.metric().served_to(kind) {
        return Err(CardState::Unavailable(Unavailable::NotServed));
    }
    let not_found = || CardState::Unavailable(Unavailable::NotFound);
    let product = match leaf.params().product_id {
        Some(id) => Some(reader.products()?.get(&id).cloned().ok_or_else(not_found)?),
        None => None,
    };
    let product = product.as_ref();
    let selection = select_harvest(reader, leaf, product, single).await?;
    let one = |amount: Option<Amount>, current: Option<Harvest>| {
        amount
            .map(|amount| Reading::One { amount, current })
            .ok_or_else(|| nothing_priced(leaf.metric()))
    };
    match selection {
        Selection::NoHarvest => one(figure(reader, leaf, product, None).await?, None),
        Selection::Fixed(id) => one(figure(reader, leaf, product, Some(id)).await?, None),
        Selection::Current(harvest) => {
            let amount = figure(reader, leaf, product, Some(harvest.id)).await?;
            one(amount, Some(harvest))
        }
        Selection::InProgress(harvests) => {
            let mut lines = Vec::with_capacity(harvests.len());
            for harvest in harvests {
                if let Some(amount) = figure(reader, leaf, product, Some(harvest.id)).await? {
                    lines.push(HarvestReading { harvest, amount });
                }
            }
            if lines.is_empty() {
                return Err(nothing_priced(leaf.metric()));
            }
            Ok(Reading::Lines(lines))
        }
    }
}

fn nothing_priced(metric: Metric) -> CardState {
    CardState::Unavailable(match metric {
        Metric::AverageSalePrice => Unavailable::NoPricedSale,
        _ => Unavailable::NoPricedPurchase,
    })
}

pub(super) async fn select_harvest(
    reader: &mut SourceReader,
    leaf: &MetricLeaf,
    product: Option<&Product>,
    single: bool,
) -> Result<Selection, CardState> {
    let not_found = CardState::Unavailable(Unavailable::NotFound);
    if !leaf.metric().takes(Param::Harvest) {
        return Ok(Selection::NoHarvest);
    }
    let Some(crop) = product.and_then(|product| product.crop.as_deref()) else {
        return if leaf.metric().only_by_harvest() {
            Err(not_found)
        } else {
            Ok(Selection::NoHarvest)
        };
    };
    if let Some(HarvestChoice::Fixed(id)) = leaf.params().harvest {
        return match reader.harvest(id)? {
            Some(harvest) if harvest.crop == crop => Ok(Selection::Fixed(harvest.id)),
            _ => Err(not_found),
        };
    }
    let in_progress = reader.harvests_in_progress(crop).await?;
    let Some(season) = leaf.params().season else {
        return match (single, in_progress.is_empty()) {
            (_, true) => Err(CardState::NoCurrentHarvest),
            (true, false) => Ok(Selection::InProgress(in_progress)),
            (false, false) => Err(not_found),
        };
    };
    in_progress
        .into_iter()
        .find(|harvest| SeasonChoice::of(harvest.season.as_deref()) == Some(season))
        .map(Selection::Current)
        .ok_or(CardState::NoCurrentHarvest)
}

pub(super) async fn figure(
    reader: &mut SourceReader,
    leaf: &MetricLeaf,
    product: Option<&Product>,
    harvest_id: Option<Uuid>,
) -> Result<Option<Amount>, CardState> {
    let params = leaf.params();
    let product_id = product.map(|product| product.id).unwrap_or_default();
    let amount = match leaf.metric() {
        Metric::AccountBalance => money(reader.account_balance(params.account_id).await??),
        Metric::CardsOwed => money(reader.cards_owed().await?),
        Metric::InterestPaid => money(reader.interest_and_discounts().await?.interest_paid),
        Metric::InterestReceived => money(reader.interest_and_discounts().await?.interest_received),
        Metric::DiscountObtained => money(reader.interest_and_discounts().await?.discount_obtained),
        Metric::DiscountGiven => money(reader.interest_and_discounts().await?.discount_given),
        Metric::ReceivableOpen => money(reader.titles(params.due_until).await?.receivable_open),
        Metric::PayableOpen => money(reader.titles(params.due_until).await?.payable_open),
        Metric::ReceivableOverdue => money(reader.titles(None).await?.receivable_overdue),
        Metric::PayableOverdue => money(reader.titles(None).await?.payable_overdue),
        Metric::NegativeCount => Amount::integer(reader.negative_balances().await?.into()),
        Metric::UnsignedContracts => Amount::integer(reader.unsigned_contracts().await?.into()),
        Metric::Stock => {
            let owner = params.owner.unwrap_or(StockOwner::Company);
            let quantity = stock(reader, harvest_id, owner, product_id).await?;
            Amount::fraction(quantity, stock_divisor(leaf, product))
        }
        Metric::ContractsToDeliver => {
            sacks(open_contracts(reader, harvest_id, product_id).await?.0)
        }
        Metric::ContractsToReceive => {
            sacks(open_contracts(reader, harvest_id, product_id).await?.1)
        }
        Metric::PositionUncovered => {
            let (to_deliver, to_receive) = open_contracts(reader, harvest_id, product_id).await?;
            let own = stock(reader, harvest_id, StockOwner::Company, product_id).await?;
            sacks(to_deliver)?.minus(sacks(own)?.plus(sacks(to_receive)?)?)
        }
        Metric::PositionBought => sacks(
            traded(reader, harvest_id, product_id, false)
                .await?
                .quantity,
        ),
        Metric::PositionSold => sacks(traded(reader, harvest_id, product_id, true).await?.quantity),
        Metric::AveragePurchasePrice => {
            return Ok(average(
                traded(reader, harvest_id, product_id, false).await?,
            )?);
        }
        Metric::AverageSalePrice => {
            return Ok(average(
                traded(reader, harvest_id, product_id, true).await?,
            )?);
        }
        Metric::ReceivingCapacity => return capacity(reader, product).await.map(Some),
        Metric::BoardPrice => money(
            reader
                .board_prices()
                .await?
                .get(&product_id)
                .copied()
                .ok_or(CardState::Unavailable(Unavailable::NoBoardPrice(Some(
                    product_id,
                ))))?
                .into(),
        ),
    }?;
    Ok(Some(amount))
}

async fn capacity(
    reader: &mut SourceReader,
    product: Option<&Product>,
) -> Result<Amount, CardState> {
    let capacity = reader.receiving_capacity().await?;
    let without_price = |product_id| CardState::Unavailable(Unavailable::NoBoardPrice(product_id));
    let first_missing = capacity.missing_board_prices.iter().min().copied();
    let Some(product) = product else {
        return Ok(money(capacity.total.ok_or(without_price(first_missing))?)?);
    };
    match capacity.per_product.get(&product.id) {
        Some(quantity) => Ok(sacks(*quantity)?),
        None => {
            let own_price_is_missing =
                capacity.total.is_some() || capacity.missing_board_prices.contains(&product.id);
            Err(without_price(if own_price_is_missing {
                Some(product.id)
            } else {
                first_missing
            }))
        }
    }
}

async fn stock(
    reader: &mut SourceReader,
    harvest_id: Option<Uuid>,
    owner: StockOwner,
    product_id: Uuid,
) -> Result<i128, Failure> {
    let stock = reader.stock(harvest_id, owner).await?;
    Ok(stock.get(&product_id).copied().unwrap_or_default())
}

async fn open_contracts(
    reader: &mut SourceReader,
    harvest_id: Option<Uuid>,
    product_id: Uuid,
) -> Result<(i128, i128), Failure> {
    let contracts = reader
        .open_contracts(harvest_id.unwrap_or_default())
        .await?;
    let open = contracts.get(&product_id).copied().unwrap_or_default();
    Ok((open.to_deliver, open.to_receive))
}

async fn traded(
    reader: &mut SourceReader,
    harvest_id: Option<Uuid>,
    product_id: Uuid,
    sold: bool,
) -> Result<Traded, Failure> {
    let positions = reader.positions(harvest_id.unwrap_or_default()).await?;
    let position = positions.get(&product_id).copied().unwrap_or_default();
    Ok(if sold { position.sold } else { position.bought })
}

pub(super) fn stock_divisor(leaf: &MetricLeaf, product: Option<&Product>) -> i128 {
    match product {
        Some(product) if product.crop.is_none() => match product.measure {
            ProductMeasure::Kilogram => GRAMS_PER_KILOGRAM,
            ProductMeasure::Liter => MILLILITERS_PER_LITER,
            ProductMeasure::Unit => 1,
        },
        _ => match leaf.params().unit {
            Some(QuantityUnit::Kilogram) => GRAMS_PER_KILOGRAM,
            Some(QuantityUnit::Ton) => GRAMS_PER_TON,
            Some(QuantityUnit::Sack) | None => GRAMS_PER_SACK,
        },
    }
}

pub fn money(cents: i128) -> Result<Amount, ArithmeticError> {
    Amount::fraction(cents, CENTS)
}

pub fn sacks(grams: i128) -> Result<Amount, ArithmeticError> {
    Amount::fraction(grams, GRAMS_PER_SACK)
}

pub fn average(traded: Traded) -> Result<Option<Amount>, ArithmeticError> {
    if traded.priced_quantity == 0 {
        return Ok(None);
    }
    money(traded.priced_value)?
        .divided_by(sacks(traded.priced_quantity)?)
        .map(Some)
}

#[cfg(test)]
mod tests;
