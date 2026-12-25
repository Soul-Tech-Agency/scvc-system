#![deny(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::collections::HashMap;

use chrono::NaiveDate;
use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::card_value::{CardState, CardValue, Failure};
use super::chart::{Chart, Chosen, Drawing, Missing, Series, SeriesKey};
use super::chart_evaluator::account_months;
use super::evaluator::{evaluate, money};
use super::reader::SourceReader;
use crate::application::ports::finance_figures::AccountMonth;
use crate::enterprise::entities::references::{Board, References};
use crate::enterprise::value_objects::amount::{Amount, ArithmeticError};
use crate::enterprise::value_objects::month_window::month_of;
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

struct Balances {
    today: i128,
    months: Vec<AccountMonth>,
}

/// The card `id` of the board, whose figures are all balances of accounts. The caller checks the
/// permissions of the past.
pub async fn evaluate_history(
    reader: &mut SourceReader,
    actor: &Actor,
    kind: CompanyKind,
    id: Uuid,
    board: &Board,
) -> Result<History, CardState> {
    let today = evaluate(reader, actor, kind, &[id], board)
        .await
        .pop()
        .ok_or(CardState::Failed(Failure::Source))?;
    let unit = match &today.state {
        CardState::Ok { unit, .. } => *unit,
        state => return Err(state.clone()),
    };
    let card = References::new(board, &|_| false).resolve(id)?;

    let mut read: HashMap<Option<Uuid>, Balances> = HashMap::new();
    let mut notes = Vec::new();
    let mut columns = Vec::new();
    for leaf in card.formula().metrics() {
        let account_id = leaf.params().account_id;
        if read.contains_key(&account_id) {
            continue;
        }
        let today = reader
            .account_balance(account_id)
            .await?
            .unwrap_or_default();
        let (shown, months) = account_months(reader, Months::Six, account_id, &mut notes).await?;
        columns = shown;
        read.insert(account_id, Balances { today, months });
    }
    notes.dedup();

    let figure = |balance: &dyn Fn(&Balances) -> Option<i128>| -> Result<Amount, Missing> {
        if read.values().any(|account| balance(account).is_none()) {
            return Err(Missing::NoAccount);
        }
        Ok(card.formula().amount(&|leaf| {
            read.get(&leaf.params().account_id)
                .and_then(balance)
                .ok_or(ArithmeticError::TooLarge)
                .and_then(money)
        })?)
    };
    let shown = |amount| card.format().shown(amount, unit);
    let current = figure(&|account| Some(account.today));
    let months: Vec<(NaiveDate, Result<Amount, Missing>)> = read
        .values()
        .next()
        .into_iter()
        .flat_map(|account| &account.months)
        .enumerate()
        .map(|(index, month)| {
            let balance = |account: &Balances| account.months.get(index)?.balance;
            (month.month, figure(&balance))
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
    let has_account = !notes.is_empty()
        || read
            .values()
            .flat_map(|account| &account.months)
            .any(|month| month.balance.is_some());
    Ok(History {
        today,
        chart: Chart {
            unit,
            chosen: Chosen::default(),
            empty: !has_account,
            notes,
            drawing: Drawing::Columns {
                columns,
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
    })
}
