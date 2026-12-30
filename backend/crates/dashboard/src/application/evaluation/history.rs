#![deny(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use chrono::NaiveDate;
use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::card_value::{CardState, CardValue, Failure, Shown, Unavailable};
use super::chart::{Chart, Chosen, Drawing, Missing, Note, Series, SeriesKey};
use super::chart_evaluator::{account_months, past_months};
use super::evaluator::{Selection, evaluate, figure, money, select_harvest, stock_divisor};
use super::reader::SourceReader;
use crate::enterprise::entities::references::{Board, References};
use crate::enterprise::value_objects::amount::{Amount, ArithmeticError};
use crate::enterprise::value_objects::formula::{MetricLeaf, StockOwner};
use crate::enterprise::value_objects::metric::Metric;
use crate::enterprise::value_objects::month_window::{MonthWindow, month_of};
use crate::enterprise::value_objects::ready_chart::Months;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub month: NaiveDate,
    pub value: String,
    pub difference: String,
}

/// A number card with its past months.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    pub today: CardValue,
    pub chart: Chart,
    pub comparison: Option<Comparison>,
}

struct Past {
    leaf: MetricLeaf,
    today: Amount,
    months: Vec<Result<Amount, Missing>>,
}

/// The card `id` of the board, whose figures all have past months, or `None` when it has a value
/// for each harvest. The caller checks the permissions of the past.
pub async fn evaluate_history(
    reader: &mut SourceReader,
    actor: &Actor,
    kind: CompanyKind,
    id: Uuid,
    board: &Board,
) -> Result<Option<History>, CardState> {
    let today = evaluate(reader, actor, kind, &[id], board)
        .await
        .pop()
        .ok_or(CardState::Failed(Failure::Source))?;
    let unit = match &today.state {
        CardState::Ok {
            shown: Shown::Lines(_),
            ..
        } => return Ok(None),
        CardState::Ok { unit, .. } => *unit,
        state => return Err(state.clone()),
    };
    let card = References::new(board, &|_| false).resolve(id)?;

    let window = MonthWindow::ending(reader.today(), Months::Six);
    let mut read: Vec<Past> = Vec::new();
    let mut notes = Vec::new();
    for leaf in card.formula().metrics() {
        if !read.iter().any(|past| past.leaf == leaf) {
            read.push(past(reader, leaf, window, &mut notes).await?);
        }
    }
    notes.dedup();

    let result = |value: &dyn Fn(&Past) -> Result<Amount, Missing>| -> Result<Amount, Missing> {
        for past in &read {
            value(past)?;
        }
        Ok(card.formula().amount(&|leaf| {
            read.iter()
                .find(|past| past.leaf == *leaf)
                .and_then(|past| value(past).ok())
                .ok_or(ArithmeticError::TooLarge)
        })?)
    };
    let shown = |amount| card.format().shown(amount, unit);
    let current = result(&|past| Ok(past.today));
    let months: Vec<(NaiveDate, Result<Amount, Missing>)> = window
        .months()
        .enumerate()
        .map(|(index, month)| {
            let value = |past: &Past| {
                past.months
                    .get(index)
                    .copied()
                    .unwrap_or(Err(Missing::NoAccount))
            };
            (month, result(&value))
        })
        .collect();

    let comparison = months
        .iter()
        .rfind(|(month, _)| *month < month_of(reader.today()))
        .and_then(|(month, amount)| {
            let (current, amount) = (current.ok()?, (*amount).ok()?);
            Some(Comparison {
                month: *month,
                value: shown(amount).ok()?,
                difference: shown(current.minus(amount).ok()?).ok()?,
            })
        });
    let has_value = !notes.is_empty()
        || read
            .iter()
            .flat_map(|past| &past.months)
            .any(|month| month.is_ok());
    Ok(Some(History {
        today,
        chart: Chart {
            encontro: None,
            unit,
            chosen: Chosen::default(),
            empty: !has_value,
            notes,
            drawing: Drawing::Columns {
                columns: past_months(window, reader.today()),
                series: vec![Series {
                    key: SeriesKey::Value,
                    points: months
                        .into_iter()
                        .map(|(_, amount)| Ok(shown(amount?)?))
                        .collect(),
                }],
            },
        },
        comparison,
    }))
}

/// The harvest in progress today is the one of every month.
async fn past(
    reader: &mut SourceReader,
    leaf: MetricLeaf,
    window: MonthWindow,
    notes: &mut Vec<Note>,
) -> Result<Past, CardState> {
    let not_found = CardState::Unavailable(Unavailable::NotFound);
    let product = match leaf.params().product_id {
        Some(id) => Some(
            reader
                .products()?
                .get(&id)
                .cloned()
                .ok_or(not_found.clone())?,
        ),
        None => None,
    };
    let product = product.as_ref();
    let harvest_id = match select_harvest(reader, &leaf, product, false).await? {
        Selection::NoHarvest => None,
        Selection::Fixed(id) => Some(id),
        Selection::Current(harvest) => Some(harvest.id),
        Selection::InProgress(_) => return Err(not_found),
    };
    let today = figure(reader, &leaf, product, harvest_id)
        .await?
        .ok_or(CardState::Failed(Failure::Source))?;
    let product_id = product.map(|product| product.id).unwrap_or_default();
    let months: Vec<Result<Amount, Missing>> = match leaf.metric() {
        Metric::Stock => reader
            .stock_by_month(StockOwner::Company, product_id, harvest_id, window)
            .await?
            .into_iter()
            .map(|quantity| Ok(Amount::fraction(quantity, stock_divisor(&leaf, product))?))
            .collect(),
        Metric::BoardPrice => reader
            .board_prices_by_month(product_id, window)
            .await?
            .into_iter()
            .map(|price| Ok(money(price.ok_or(Missing::NoBoardPrice)?.into())?))
            .collect(),
        _ => account_months(reader, Months::Six, leaf.params().account_id, notes)
            .await?
            .1
            .into_iter()
            .map(|month| Ok(money(month.balance.ok_or(Missing::NoAccount)?)?))
            .collect(),
    };
    Ok(Past {
        leaf,
        today,
        months,
    })
}
