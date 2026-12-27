#![deny(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::NaiveDate;
use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::card_value::{CardState, Unavailable};
use super::chart::{Missing, Note};
use super::evaluator::{average, money, precedence, sacks, stock_divisor};
use super::reader::SourceReader;
use crate::application::catalog::{month_refusal, reads_payroll};
use crate::application::ports::finance_figures::{
    AccountMonth, CategoryAmount, CategoryKind, MonthAmount, Position, Traded,
};
use crate::application::ports::product_catalog::Product;
use crate::enterprise::value_objects::amount::{Amount, ArithmeticError};
use crate::enterprise::value_objects::formula::{HarvestChoice, MetricLeaf, StockOwner};
use crate::enterprise::value_objects::metric::Metric;
use crate::enterprise::value_objects::month_window::MonthWindow;

const NOT_FOUND: CardState = CardState::Unavailable(Unavailable::NotFound);
const NOT_SERVED: CardState = CardState::Unavailable(Unavailable::NotServed);

pub type Cents = Result<i128, Missing>;
pub type Point = Result<Amount, Missing>;

pub struct CategoryFigure {
    pub is_payroll: bool,
    pub months: Vec<Cents>,
}

/// The state of a chart of these figures the member may not read or the company does not have,
/// to be asked before a transaction is opened.
pub fn refusal(leaves: &[MetricLeaf], actor: &Actor, kind: CompanyKind) -> Option<CardState> {
    leaves
        .iter()
        .filter_map(|leaf| month_refusal(leaf, actor, kind))
        .min_by_key(precedence)
}

/// The months of every figure of one chart. The categories are read first and all of them: only
/// the reading tells a payroll one, whose refusal wins over any other state, and nobody knows
/// what one that failed is.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the series of a chart, S2c-2b of ADR 0030, read it"
    )
)]
pub async fn figures(
    reader: &mut SourceReader,
    actor: &Actor,
    kind: CompanyKind,
    leaves: &[MetricLeaf],
    window: MonthWindow,
    notes: &mut Vec<Note>,
) -> Result<HashMap<MetricLeaf, Vec<Point>>, CardState> {
    if let Some(refusal) = refusal(leaves, actor, kind) {
        return Err(refusal);
    }
    let products: BTreeSet<Uuid> = leaves
        .iter()
        .filter_map(|leaf| leaf.params().product_id)
        .collect();
    reader.load_products(products.into_iter().collect()).await;
    let harvests: BTreeSet<Uuid> = leaves
        .iter()
        .filter_map(|leaf| match leaf.params().harvest {
            Some(HarvestChoice::Fixed(id)) => Some(id),
            _ => None,
        })
        .collect();
    reader.load_harvests(harvests.into_iter().collect()).await;

    let (categories, others): (Vec<MetricLeaf>, Vec<MetricLeaf>) = leaves
        .iter()
        .copied()
        .partition(|leaf| leaf.metric() == Metric::CategoryAmount);
    let mut read = HashMap::new();
    let mut problems = Vec::new();
    for leaf in categories {
        match figure(reader, actor, &leaf, window, notes).await {
            Ok(months) => {
                read.insert(leaf, months);
            }
            Err(problem) => problems.push(problem),
        }
    }
    let unknown = problems
        .iter()
        .filter(|problem| matches!(problem, CardState::NoPermission | CardState::Failed(_)))
        .min_by_key(|problem| precedence(problem));
    if let Some(unknown) = unknown {
        return Err(unknown.clone());
    }
    for leaf in others {
        match figure(reader, actor, &leaf, window, notes).await {
            Ok(months) => {
                read.insert(leaf, months);
            }
            Err(problem) => problems.push(problem),
        }
    }
    match problems.into_iter().min_by_key(precedence) {
        Some(problem) => Err(problem),
        None => Ok(read),
    }
}

async fn figure(
    reader: &mut SourceReader,
    actor: &Actor,
    leaf: &MetricLeaf,
    window: MonthWindow,
    notes: &mut Vec<Note>,
) -> Result<Vec<Point>, CardState> {
    let params = leaf.params();
    let account_id = params.account_id;
    Ok(match leaf.metric() {
        Metric::AccountBalance => {
            let months = account_months(reader, account_id, window, notes).await?;
            reais(months.iter().map(balance))
        }
        Metric::MoneyIn => {
            let months = account_months(reader, account_id, window, notes).await?;
            reais(months.iter().map(|month| Ok(month.money_in)))
        }
        Metric::MoneyOut => {
            let months = account_months(reader, account_id, window, notes).await?;
            reais(months.iter().map(|month| Ok(month.money_out)))
        }
        Metric::ExpensesWithoutPersonnel => reais(expenses(reader, window, false).await?),
        Metric::ExpensesWithPersonnel => reais(expenses(reader, window, true).await?),
        Metric::CategoryAmount => {
            let category_id = params.category_id.ok_or(NOT_FOUND)?;
            reais(category(reader, actor, category_id, window).await?.months)
        }
        Metric::GrainBought => {
            traded(reader, leaf, window, |month| traded_sacks(month.bought)).await?
        }
        Metric::GrainSold => traded(reader, leaf, window, |month| traded_sacks(month.sold)).await?,
        Metric::GrainBoughtValue => {
            traded(reader, leaf, window, |month| traded_value(month.bought)).await?
        }
        Metric::GrainSoldValue => {
            traded(reader, leaf, window, |month| traded_value(month.sold)).await?
        }
        Metric::MonthPurchasePrice => {
            traded(reader, leaf, window, |month| purchase_price(month.bought)).await?
        }
        Metric::MonthSalePrice => {
            traded(reader, leaf, window, |month| sale_price(month.sold)).await?
        }
        Metric::Stock => {
            let (product, harvest_id) = chosen(reader, leaf)?;
            let owner = params.owner.unwrap_or(StockOwner::Company);
            let divisor = stock_divisor(leaf, Some(&product));
            stock(reader, owner, product.id, harvest_id, window)
                .await?
                .into_iter()
                .map(|quantity| Ok(Amount::fraction(quantity, divisor)?))
                .collect()
        }
        Metric::BoardPrice => {
            let (product, _) = chosen_grain(reader, leaf)?;
            board_prices(reader, product.id, window).await?
        }
        _ => return Err(NOT_SERVED),
    })
}

/// The product and the harvest of the figure, among the ones loaded for the whole chart. Without
/// a harvest it is every one and sem safra; the current one has no meaning month by month.
fn chosen(reader: &SourceReader, leaf: &MetricLeaf) -> Result<(Product, Option<Uuid>), CardState> {
    let params = leaf.params();
    let product_id = params.product_id.ok_or(NOT_FOUND)?;
    let product = reader.products()?.get(&product_id).ok_or(NOT_FOUND)?;
    let harvest_id = match params.harvest {
        None if params.season.is_none() => None,
        Some(HarvestChoice::Fixed(id)) => {
            let harvest = reader.harvest(id)?.ok_or(NOT_FOUND)?;
            if product.crop.as_ref() != Some(&harvest.crop) {
                return Err(NOT_FOUND);
            }
            Some(id)
        }
        _ => return Err(NOT_SERVED),
    };
    Ok((product.clone(), harvest_id))
}

fn chosen_grain(
    reader: &SourceReader,
    leaf: &MetricLeaf,
) -> Result<(Product, Option<Uuid>), CardState> {
    let (product, harvest_id) = chosen(reader, leaf)?;
    if product.crop.is_none() {
        return Err(NOT_FOUND);
    }
    Ok((product, harvest_id))
}

async fn traded(
    reader: &mut SourceReader,
    leaf: &MetricLeaf,
    window: MonthWindow,
    point: fn(&Position) -> Point,
) -> Result<Vec<Point>, CardState> {
    let (product, harvest_id) = chosen_grain(reader, leaf)?;
    let months = trades(reader, product.id, harvest_id, window).await?;
    Ok(months.iter().map(point).collect())
}

fn reais(months: impl IntoIterator<Item = Cents>) -> Vec<Point> {
    months.into_iter().map(|cents| Ok(money(cents?)?)).collect()
}

pub async fn account_months(
    reader: &mut SourceReader,
    account_id: Option<Uuid>,
    window: MonthWindow,
    notes: &mut Vec<Note>,
) -> Result<Vec<AccountMonth>, CardState> {
    let read = reader.account_months(account_id, window).await??;
    if read.dated_ahead {
        notes.push(Note::MoneyDatedAhead);
    }
    Ok(window
        .months()
        .map(|month| {
            read.months
                .iter()
                .find(|read| read.month == month)
                .copied()
                .unwrap_or(AccountMonth {
                    month,
                    ..AccountMonth::default()
                })
        })
        .collect())
}

pub fn balance(month: &AccountMonth) -> Cents {
    month.balance.ok_or(Missing::NoAccount)
}

/// Whether an amount enters a figure with or without the payroll.
pub fn counts(amount: &CategoryAmount, with_payroll: bool) -> bool {
    with_payroll || !amount.payroll
}

/// The payroll counts in any category, and the rest only in those of the expense report.
pub async fn expenses(
    reader: &mut SourceReader,
    window: MonthWindow,
    with_personnel: bool,
) -> Result<Vec<Cents>, CardState> {
    let read = reader
        .categories_by_month(CategoryKind::Expense, window)
        .await?;
    Ok(window
        .months()
        .map(|month| {
            sum(read
                .iter()
                .flat_map(|category| {
                    category
                        .amounts
                        .iter()
                        .filter(move |amount| amount.payroll || !category.outside)
                })
                .filter(|amount| amount.month == month && counts(amount, with_personnel))
                .map(|amount| Ok(amount.amount)))
        })
        .collect())
}

/// Only the reading tells a payroll category, refused to who can't read the payroll. In another
/// one the payroll is left out for everyone.
pub async fn category(
    reader: &mut SourceReader,
    actor: &Actor,
    category_id: Uuid,
    window: MonthWindow,
) -> Result<CategoryFigure, CardState> {
    let category = reader
        .category_by_month(category_id, window)
        .await?
        .ok_or(CardState::Unavailable(Unavailable::NotFound))?;
    let is_payroll = category.is_payroll;
    if is_payroll && !reads_payroll(actor) {
        return Err(CardState::NoPermission);
    }
    let months = window
        .months()
        .map(|month| {
            sum(category
                .amounts
                .iter()
                .filter(|amount| amount.month == month && counts(amount, is_payroll))
                .map(|amount| Ok(amount.amount)))
        })
        .collect();
    Ok(CategoryFigure { is_payroll, months })
}

pub async fn trades(
    reader: &mut SourceReader,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    window: MonthWindow,
) -> Result<Vec<Position>, CardState> {
    let read = reader
        .trades_by_month(product_id, harvest_id, window)
        .await?;
    Ok(window
        .months()
        .map(|month| {
            read.iter()
                .find(|read| read.month == month)
                .map(|read| read.trades)
                .unwrap_or_default()
        })
        .collect())
}

pub fn traded_sacks(traded: Traded) -> Point {
    Ok(sacks(traded.quantity)?)
}

pub fn traded_value(traded: Traded) -> Point {
    Ok(money(traded.priced_value)?)
}

pub fn purchase_price(bought: Traded) -> Point {
    average(bought)?.ok_or(Missing::NoPricedPurchase)
}

pub fn sale_price(sold: Traded) -> Point {
    average(sold)?.ok_or(Missing::NoPricedSale)
}

/// In the smallest unit of the product.
pub async fn stock(
    reader: &mut SourceReader,
    owner: StockOwner,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    window: MonthWindow,
) -> Result<Vec<i128>, CardState> {
    let read = reader
        .stock_by_month(owner, product_id, harvest_id, window)
        .await?;
    Ok((0..window.months().count())
        .map(|index| read.get(index).copied().unwrap_or_default())
        .collect())
}

pub async fn board_prices(
    reader: &mut SourceReader,
    product_id: Uuid,
    window: MonthWindow,
) -> Result<Vec<Point>, CardState> {
    let read = reader.board_prices_by_month(product_id, window).await?;
    Ok((0..window.months().count())
        .map(|index| {
            let price = read.get(index).copied().flatten();
            Ok(money(price.ok_or(Missing::NoBoardPrice)?.into())?)
        })
        .collect())
}

/// The grain that left, charged or not. A withdrawal undone counts unless its movement was
/// reversed: then only its charge was canceled.
pub async fn withdrawn(
    reader: &mut SourceReader,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    window: MonthWindow,
) -> Result<Vec<Point>, CardState> {
    let withdrawn = reader
        .withdrawn_by_month(product_id, harvest_id, window)
        .await?;
    let undone: Vec<Uuid> = withdrawn
        .iter()
        .filter_map(|withdrawn| withdrawn.undone_movement)
        .collect();
    let reversed = if undone.is_empty() {
        HashSet::new()
    } else {
        reader.reversed_movements(&undone).await?
    };
    let mut months: HashMap<NaiveDate, i128> = HashMap::new();
    for withdrawn in withdrawn {
        if withdrawn
            .undone_movement
            .is_some_and(|movement| reversed.contains(&movement))
        {
            continue;
        }
        let month = months.entry(withdrawn.month).or_default();
        *month = month
            .checked_add(withdrawn.quantity)
            .ok_or(CardState::TooLarge)?;
    }
    Ok(by_month(window, months.into_iter(), sacks))
}

/// What the scale weighed in and out.
pub async fn weighed(
    reader: &mut SourceReader,
    product_id: Uuid,
    window: MonthWindow,
) -> Result<(Vec<Point>, Vec<Point>), CardState> {
    let read = reader.weighed_by_month(product_id, window).await?;
    let inbound = read.iter().map(|weighed| (weighed.month, weighed.inbound));
    let outbound = read.iter().map(|weighed| (weighed.month, weighed.outbound));
    Ok((
        by_month(window, inbound, sacks),
        by_month(window, outbound, sacks),
    ))
}

pub async fn lost(
    reader: &mut SourceReader,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    window: MonthWindow,
) -> Result<Vec<Point>, CardState> {
    let read = reader
        .losses_by_month(product_id, harvest_id, window)
        .await?;
    Ok(by_month(window, amounts(&read), sacks))
}

pub async fn input_purchases(
    reader: &mut SourceReader,
    window: MonthWindow,
) -> Result<Vec<Point>, CardState> {
    let read = reader.input_purchases_by_month(window).await?;
    Ok(by_month(window, amounts(&read), money))
}

pub async fn harvested(
    reader: &mut SourceReader,
    harvest_ids: &[Uuid],
    window: MonthWindow,
) -> Result<Vec<Point>, CardState> {
    let read = reader.harvested_by_month(harvest_ids, window).await?;
    Ok(by_month(window, amounts(&read), sacks))
}

fn amounts(read: &[MonthAmount]) -> impl Iterator<Item = (NaiveDate, i128)> {
    read.iter().map(|month| (month.month, month.amount))
}

/// One point per month of the window; a month that was not read is zero.
fn by_month(
    window: MonthWindow,
    read: impl Iterator<Item = (NaiveDate, i128)>,
    shown: fn(i128) -> Result<Amount, ArithmeticError>,
) -> Vec<Point> {
    let read: HashMap<NaiveDate, i128> = read.collect();
    window
        .months()
        .map(|month| Ok(shown(read.get(&month).copied().unwrap_or_default())?))
        .collect()
}

pub fn less(one: i128, other: i128) -> Cents {
    one.checked_sub(other).ok_or(Missing::TooLarge)
}

pub fn sum(amounts: impl IntoIterator<Item = Cents>) -> Cents {
    amounts.into_iter().try_fold(0_i128, |sum, amount| {
        sum.checked_add(amount?).ok_or(Missing::TooLarge)
    })
}

#[cfg(test)]
mod tests;
