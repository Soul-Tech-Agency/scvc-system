#![deny(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::cmp::Reverse;
use std::collections::HashMap;

use chrono::NaiveDate;
use shared_kernel::Actor;
use uuid::Uuid;

use super::card_value::{CardState, Unavailable};
use super::chart::{
    Bar, BarName, Chart, Column, Dates, Delay, Drawing, Missing, Note, Rest, Series, SeriesKey,
    Total,
};
use super::reader::SourceReader;
use crate::application::catalog::reads_payroll;
use crate::application::ports::finance_figures::{
    AccountMonth, CategoryKind, CategoryMonths, OpenSchedule, OpenSide, PartnerAmount,
};
use crate::enterprise::value_objects::amount::{Amount, ArithmeticError};
use crate::enterprise::value_objects::card_format::CardFormat;
use crate::enterprise::value_objects::month_window::{MonthWindow, month_of};
use crate::enterprise::value_objects::ready_chart::{ChartPeriod, Months, ReadyChart};
use crate::enterprise::value_objects::unit::Unit;

const CENTS: i128 = 100;
const MAX_BARS: usize = 8;
const PERSONNEL: &str = "personnel";
const NO_PARTNER: &str = "no_partner";

type Cents = Result<i128, Missing>;

pub async fn evaluate_chart(
    reader: &mut SourceReader,
    actor: &Actor,
    chart: &ReadyChart,
) -> Result<Chart, CardState> {
    if !chart.id().readable_by(actor) {
        return Err(CardState::NoPermission);
    }
    match *chart {
        ReadyChart::MoneyInAndOut { months, account_id } => {
            let mut notes = vec![accounts_note(account_id)];
            let (columns, read) = account_months(reader, months, account_id, &mut notes).await?;
            Ok(columns_chart(
                columns,
                notes,
                [
                    (SeriesKey::MoneyIn, each(&read, |month| Ok(month.money_in))),
                    (
                        SeriesKey::MoneyOut,
                        each(&read, |month| Ok(month.money_out)),
                    ),
                ],
            ))
        }
        ReadyChart::AccountBalanceByMonth { months, account_id } => {
            let mut notes: Vec<Note> = account_id.map(|_| Note::OneAccount).into_iter().collect();
            let (columns, read) = account_months(reader, months, account_id, &mut notes).await?;
            let has_account = notes.contains(&Note::MoneyDatedAhead)
                || read.iter().any(|month| month.balance.is_some());
            let balances = each(&read, |month| month.balance.ok_or(Missing::NoAccount));
            Ok(Chart {
                empty: !has_account,
                ..columns_chart(columns, notes, [(SeriesKey::Balance, balances)])
            })
        }
        ReadyChart::MoneyLeftByMonth { months, account_id } => {
            let mut notes = vec![Note::NotProfit, accounts_note(account_id)];
            let (columns, read) = account_months(reader, months, account_id, &mut notes).await?;
            let left = each(&read, |month| less(month.money_in, month.money_out));
            Ok(columns_chart(columns, notes, [(SeriesKey::Left, left)]))
        }
        ReadyChart::OpenByDueMonth => open_by_due_month(reader).await,
        ReadyChart::ExpectedCash => expected_cash(reader).await,
        ReadyChart::OverdueByDelay => overdue_by_delay(reader).await,
        ReadyChart::BalanceByAccount => {
            let accounts = reader.account_balances().await?;
            let has_account = !accounts.is_empty();
            let amounts = accounts.into_iter().map(|account| Ranked {
                key: account.id.to_string(),
                name: BarName::Text(account.name),
                amount: account.balance,
            });
            Ok(Chart {
                empty: !has_account,
                ..bars_chart(amounts.collect(), None, Vec::new(), false)?
            })
        }
        ReadyChart::ExpensesByCategory { period } => {
            expenses_by_category(reader, actor, period).await
        }
        ReadyChart::IncomeByCategory { period } => {
            let window = MonthWindow::of(reader.today(), period);
            let read = reader
                .categories_by_month(CategoryKind::Income, window)
                .await?;
            let amounts = own_categories(&read)?;
            bars_chart(amounts, Some(window), vec![Note::OffsetsIncluded], false)
        }
        ReadyChart::ExpensesByMonth { months } => expenses_by_month(reader, actor, months).await,
        ReadyChart::CategoryByMonth {
            months,
            category_id,
        } => category_by_month(reader, actor, months, category_id).await,
        ReadyChart::PaidBySupplier { period } => {
            let window = MonthWindow::of(reader.today(), period);
            let paid = reader.paid_by_partner(window).await?;
            let amounts = by_partner(reader, paid).await?;
            let notes = vec![
                Note::PayrollLeftOut,
                Note::GrainAndWithheldLeftOut,
                Note::OffsetsIncluded,
            ];
            bars_chart(amounts, Some(window), notes, true)
        }
        ReadyChart::ReceivableByClient => {
            let open = reader.open_by_partner(OpenSide::ToReceive).await?;
            bars_chart(by_partner(reader, open).await?, None, Vec::new(), false)
        }
        ReadyChart::PayableBySupplier => {
            let open = reader.open_by_partner(OpenSide::ToPay).await?;
            let amounts = by_partner(reader, open).await?;
            bars_chart(amounts, None, vec![Note::PayrollLeftOut], true)
        }
        ReadyChart::PayableByCategory => {
            let open = reader.payable_by_category().await?;
            let amounts = open.into_iter().map(|category| Ranked {
                key: category.id.to_string(),
                name: BarName::Text(category.name),
                amount: category.amount,
            });
            bars_chart(amounts.collect(), None, vec![Note::PayrollLeftOut], true)
        }
    }
}

fn accounts_note(account_id: Option<Uuid>) -> Note {
    match account_id {
        Some(_) => Note::OneAccount,
        None => Note::TransfersLeftOut,
    }
}

pub async fn account_months(
    reader: &mut SourceReader,
    months: Months,
    account_id: Option<Uuid>,
    notes: &mut Vec<Note>,
) -> Result<(Vec<Column>, Vec<AccountMonth>), CardState> {
    let window = MonthWindow::ending(reader.today(), months);
    let read = reader
        .account_months(account_id, window)
        .await?
        .ok_or(CardState::Unavailable(Unavailable::NotFound))?;
    if read.dated_ahead {
        notes.push(Note::MoneyDatedAhead);
    }
    let by_month = window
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
        .collect();
    Ok((past_months(window, reader.today()), by_month))
}

fn past_months(window: MonthWindow, today: NaiveDate) -> Vec<Column> {
    window
        .months()
        .map(|month| Column::Month {
            month,
            in_progress: month == month_of(today),
        })
        .collect()
}

fn due_months(window: MonthWindow) -> impl Iterator<Item = Column> {
    window.months().map(|month| Column::Month {
        month,
        in_progress: false,
    })
}

async fn open_by_due_month(reader: &mut SourceReader) -> Result<Chart, CardState> {
    let window = MonthWindow::starting(reader.today(), Months::Six);
    let open = reader.open_by_due(window.until).await?;
    let points = |schedule: &OpenSchedule| {
        let mut points = vec![overdue(schedule)];
        points.extend(window.months().map(|month| Ok(due_in(schedule, month))));
        points.push(Ok(schedule.later));
        points
    };
    let columns = [Column::Overdue]
        .into_iter()
        .chain(due_months(window))
        .chain([Column::Later])
        .collect();
    Ok(columns_chart(
        columns,
        Vec::new(),
        [
            (SeriesKey::ToReceive, points(&open.receivable)),
            (SeriesKey::ToPay, points(&open.payable)),
        ],
    ))
}

async fn expected_cash(reader: &mut SourceReader) -> Result<Chart, CardState> {
    let window = MonthWindow::starting(reader.today(), Months::Six);
    let balance = reader.account_balance(None).await?.unwrap_or_default();
    let open = reader.open_by_due(window.until).await?;
    let (receivable, payable) = (&open.receivable, &open.payable);
    let net = |receivable: Cents, payable: Cents| less(receivable?, payable?);

    let mut expected = sum([Ok(balance), net(overdue(receivable), overdue(payable))]);
    let mut points = Vec::new();
    for month in window.months() {
        let due = net(Ok(due_in(receivable, month)), Ok(due_in(payable, month)));
        expected = sum([expected, due]);
        points.push(expected);
    }
    points.push(sum([
        expected,
        net(Ok(receivable.later), Ok(payable.later)),
    ]));
    let columns = due_months(window).chain([Column::Later]).collect();
    Ok(columns_chart(
        columns,
        vec![Note::ExpectedCash],
        [(SeriesKey::Expected, points)],
    ))
}

async fn overdue_by_delay(reader: &mut SourceReader) -> Result<Chart, CardState> {
    let window = MonthWindow::starting(reader.today(), Months::Six);
    let open = reader.open_by_due(window.until).await?;
    let points = |schedule: &OpenSchedule| delays(schedule).into_iter().map(Ok).collect();
    let columns = [Delay::To30, Delay::To60, Delay::To90, Delay::Over90]
        .map(Column::Late)
        .into();
    Ok(columns_chart(
        columns,
        Vec::new(),
        [
            (SeriesKey::ToReceive, points(&open.receivable)),
            (SeriesKey::ToPay, points(&open.payable)),
        ],
    ))
}

fn delays(schedule: &OpenSchedule) -> [i128; 4] {
    [
        schedule.overdue_to_30_days,
        schedule.overdue_31_to_60_days,
        schedule.overdue_61_to_90_days,
        schedule.overdue_over_90_days,
    ]
}

fn overdue(schedule: &OpenSchedule) -> Cents {
    sum(delays(schedule).map(Ok))
}

fn due_in(schedule: &OpenSchedule, month: NaiveDate) -> i128 {
    schedule.by_month.get(&month).copied().unwrap_or_default()
}

async fn expenses_by_category(
    reader: &mut SourceReader,
    actor: &Actor,
    period: ChartPeriod,
) -> Result<Chart, CardState> {
    let window = MonthWindow::of(reader.today(), period);
    let read = reader
        .categories_by_month(CategoryKind::Expense, window)
        .await?;
    let sees_payroll = reads_payroll(actor);
    let mut amounts = own_categories(&read)?;
    let mut payroll = amounts_of(&read, true).peekable();
    if sees_payroll && payroll.peek().is_some() {
        amounts.push(Ranked {
            key: PERSONNEL.to_string(),
            name: BarName::Personnel,
            amount: total(payroll)?,
        });
    }
    bars_chart(
        amounts,
        Some(window),
        expense_notes(sees_payroll),
        !sees_payroll,
    )
}

async fn expenses_by_month(
    reader: &mut SourceReader,
    actor: &Actor,
    months: Months,
) -> Result<Chart, CardState> {
    let window = MonthWindow::ending(reader.today(), months);
    let read = reader
        .categories_by_month(CategoryKind::Expense, window)
        .await?;
    let sees_payroll = reads_payroll(actor);
    let points = window
        .months()
        .map(|month| {
            sum(read
                .iter()
                .flat_map(|category| {
                    let counted = category.amounts.iter().filter(move |amount| {
                        if amount.payroll {
                            sees_payroll
                        } else {
                            !category.outside
                        }
                    });
                    counted.filter(|amount| amount.month == month)
                })
                .map(|amount| Ok(amount.amount)))
        })
        .collect();
    Ok(columns_chart(
        past_months(window, reader.today()),
        expense_notes(sees_payroll),
        [(SeriesKey::Expenses, points)],
    ))
}

fn expense_notes(sees_payroll: bool) -> Vec<Note> {
    let hidden = (!sees_payroll).then_some(Note::PayrollHidden);
    hidden
        .into_iter()
        .chain([Note::GrainAndWithheldLeftOut, Note::OffsetsIncluded])
        .collect()
}

async fn category_by_month(
    reader: &mut SourceReader,
    actor: &Actor,
    months: Months,
    category_id: Uuid,
) -> Result<Chart, CardState> {
    let window = MonthWindow::ending(reader.today(), months);
    let category = reader
        .category_by_month(category_id, window)
        .await?
        .ok_or(CardState::Unavailable(Unavailable::NotFound))?;
    if category.is_payroll && !reads_payroll(actor) {
        return Err(CardState::NoPermission);
    }
    let points = window
        .months()
        .map(|month| {
            sum(category
                .amounts
                .iter()
                .filter(|amount| amount.month == month)
                .filter(|amount| category.is_payroll || !amount.payroll)
                .map(|amount| Ok(amount.amount)))
        })
        .collect();
    let left_out = (!category.is_payroll).then_some(Note::PayrollLeftOut);
    Ok(columns_chart(
        past_months(window, reader.today()),
        left_out
            .into_iter()
            .chain([Note::OffsetsIncluded])
            .collect(),
        [(SeriesKey::Category, points)],
    ))
}

struct Ranked {
    key: String,
    name: BarName,
    amount: i128,
}

/// Names only the partners that may be drawn: those with one of the first bars and their ties.
async fn by_partner(
    reader: &mut SourceReader,
    read: Vec<PartnerAmount>,
) -> Result<Vec<Ranked>, CardState> {
    let mut sizes: Vec<u128> = read
        .iter()
        .map(|partner| partner.amount.unsigned_abs())
        .collect();
    sizes.sort_unstable_by_key(|size| Reverse(*size));
    let smallest = bars_drawn(sizes.len())
        .checked_sub(1)
        .and_then(|last| sizes.get(last))
        .copied()
        .unwrap_or_default();
    let drawn: Vec<Uuid> = read
        .iter()
        .filter(|partner| partner.amount.unsigned_abs() >= smallest)
        .filter_map(|partner| partner.partner_id)
        .collect();
    let mut names = if drawn.is_empty() {
        HashMap::new()
    } else {
        reader.partner_names(&drawn).await?
    };
    Ok(read
        .into_iter()
        .map(|partner| Ranked {
            key: partner
                .partner_id
                .map_or_else(|| NO_PARTNER.to_string(), |id| id.to_string()),
            name: match partner.partner_id {
                Some(id) => names
                    .remove(&id)
                    .map_or(BarName::RemovedPartner, BarName::Text),
                None => BarName::NoPartner,
            },
            amount: partner.amount,
        })
        .collect())
}

fn bars_drawn(count: usize) -> usize {
    if count > MAX_BARS {
        MAX_BARS.saturating_sub(1)
    } else {
        count
    }
}

fn own_categories(read: &[CategoryMonths]) -> Result<Vec<Ranked>, CardState> {
    read.iter()
        .filter(|category| !category.outside)
        .filter(|category| category.amounts.iter().any(|amount| !amount.payroll))
        .map(|category| {
            Ok(Ranked {
                key: category.id.to_string(),
                name: BarName::Text(category.name.clone()),
                amount: total(amounts_of(std::slice::from_ref(category), false))?,
            })
        })
        .collect()
}

fn amounts_of(read: &[CategoryMonths], payroll: bool) -> impl Iterator<Item = i128> {
    read.iter()
        .flat_map(|category| &category.amounts)
        .filter(move |amount| amount.payroll == payroll)
        .map(|amount| amount.amount)
}

fn bars_chart(
    mut amounts: Vec<Ranked>,
    period: Option<MonthWindow>,
    notes: Vec<Note>,
    without_personnel: bool,
) -> Result<Chart, CardState> {
    amounts.sort_by(|one, other| {
        let size = |ranked: &Ranked| ranked.amount.unsigned_abs();
        size(other)
            .cmp(&size(one))
            .then_with(|| bar_text(&one.name).cmp(bar_text(&other.name)))
            .then_with(|| one.key.cmp(&other.key))
    });
    let shown = bars_drawn(amounts.len());
    let sum_of = |ranked: &[Ranked]| total(ranked.iter().map(|ranked| ranked.amount));
    let whole = shown_money(sum_of(&amounts)?)?;
    let rest = amounts.split_off(shown);
    let rest = match rest.len() {
        0 => None,
        count => Some(Rest {
            count,
            value: shown_money(sum_of(&rest)?)?,
        }),
    };
    let is_zero = amounts.iter().all(|ranked| ranked.amount == 0);
    let bars = amounts
        .into_iter()
        .map(|ranked| {
            Ok(Bar {
                key: ranked.key,
                name: ranked.name,
                value: shown_money(ranked.amount)?,
            })
        })
        .collect::<Result<_, ArithmeticError>>()?;
    Ok(Chart {
        empty: is_zero,
        notes,
        drawing: Drawing::Bars {
            period: period.map(|window| Dates {
                from: window.from,
                to: window.last_day(),
            }),
            bars,
            rest,
            total: Total {
                without_personnel,
                value: whole,
            },
        },
    })
}

fn bar_text(name: &BarName) -> &str {
    match name {
        BarName::Text(text) => text,
        BarName::Personnel => "Pessoal",
        BarName::NoPartner | BarName::RemovedPartner => "",
    }
}

fn columns_chart<const N: usize>(
    columns: Vec<Column>,
    notes: Vec<Note>,
    series: [(SeriesKey, Vec<Cents>); N],
) -> Chart {
    let empty = series
        .iter()
        .flat_map(|(_, points)| points)
        .all(|point| matches!(point, Ok(0) | Err(Missing::NoAccount)));
    Chart {
        empty,
        notes,
        drawing: Drawing::Columns {
            columns,
            series: series
                .into_iter()
                .map(|(key, points)| Series {
                    key,
                    points: points
                        .into_iter()
                        .map(|point| Ok(shown_money(point?)?))
                        .collect(),
                })
                .collect(),
        },
    }
}

fn each(months: &[AccountMonth], figure: impl Fn(&AccountMonth) -> Cents) -> Vec<Cents> {
    months.iter().map(figure).collect()
}

fn less(one: i128, other: i128) -> Cents {
    one.checked_sub(other).ok_or(Missing::TooLarge)
}

fn sum(amounts: impl IntoIterator<Item = Cents>) -> Cents {
    amounts.into_iter().try_fold(0_i128, |sum, amount| {
        sum.checked_add(amount?).ok_or(Missing::TooLarge)
    })
}

fn total(amounts: impl Iterator<Item = i128>) -> Result<i128, CardState> {
    sum(amounts.map(Ok)).map_err(|_| CardState::TooLarge)
}

fn shown_money(cents: i128) -> Result<String, ArithmeticError> {
    CardFormat::Auto.shown(Amount::fraction(cents, CENTS)?, Unit::Brl)
}

#[cfg(test)]
mod tests;
