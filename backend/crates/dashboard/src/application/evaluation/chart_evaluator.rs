#![deny(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::card_value::{CardState, Unavailable};
use super::chart::{
    Bar, BarName, Chart, Chosen, Column, Dates, Delay, Drawing, Missing, Note, Rest, Series,
    SeriesKey, Total,
};
use super::evaluator::{GRAMS_PER_SACK, money, sacks};
use super::month_figures::{self, Cents, Point, balance, counts, less, sum};
use super::reader::SourceReader;
use crate::application::catalog::reads_payroll;
use crate::application::ports::finance_figures::{
    AccountMonth, CategoryKind, CategoryMonths, OpenSchedule, OpenSide, PartnerAmount, Traded,
};
use crate::enterprise::value_objects::amount::{Amount, ArithmeticError};
use crate::enterprise::value_objects::card_format::CardFormat;
use crate::enterprise::value_objects::formula::StockOwner;
use crate::enterprise::value_objects::month_window::{MonthWindow, month_of};
use crate::enterprise::value_objects::ready_chart::{
    ChartId, ChartPeriod, GrainMonths, Months, ReadyChart,
};
use crate::enterprise::value_objects::unit::Unit;

const CENTS: i128 = 100;
/// Of a hectare.
const SQUARE_METERS: i128 = 10_000;
const MAX_BARS: usize = 8;
const PERSONNEL: &str = "personnel";
const NO_PARTNER: &str = "no_partner";
const NO_HARVEST: &str = "no_harvest";

/// The state of a chart the member may not read or the company does not have, before any reading.
pub fn refusal(chart: ChartId, actor: &Actor, kind: CompanyKind) -> Option<CardState> {
    if !chart.readable_by(actor) {
        return Some(CardState::NoPermission);
    }
    (!chart.served_to(kind)).then_some(CardState::Unavailable(Unavailable::NotServed))
}

pub async fn evaluate_chart(
    reader: &mut SourceReader,
    actor: &Actor,
    kind: CompanyKind,
    chart: &ReadyChart,
) -> Result<Chart, CardState> {
    if let Some(refusal) = refusal(chart.id(), actor, kind) {
        return Err(refusal);
    }
    match *chart {
        ReadyChart::MoneyInAndOut { months, account_id } => {
            let mut notes = vec![accounts_note(account_id)];
            let window = MonthWindow::ending(reader.today(), months);
            let read =
                month_figures::account_months(reader, account_id, window, &mut notes).await?;
            Ok(columns_chart(
                past_months(window, reader.today()),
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
            let window = MonthWindow::ending(reader.today(), months);
            let read =
                month_figures::account_months(reader, account_id, window, &mut notes).await?;
            let has_account = notes.contains(&Note::MoneyDatedAhead)
                || read.iter().any(|month| month.balance.is_some());
            let columns = past_months(window, reader.today());
            let balances = each(&read, balance);
            Ok(Chart {
                empty: !has_account,
                ..columns_chart(columns, notes, [(SeriesKey::Balance, balances)])
            })
        }
        ReadyChart::MoneyLeftByMonth { months, account_id } => {
            let mut notes = vec![Note::NotProfit, accounts_note(account_id)];
            let window = MonthWindow::ending(reader.today(), months);
            let read =
                month_figures::account_months(reader, account_id, window, &mut notes).await?;
            let columns = past_months(window, reader.today());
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
            bars_chart(amounts, None, left_out_of_payable(reader).await?, true)
        }
        ReadyChart::PayableByCategory => {
            let open = reader.payable_by_category().await?;
            let amounts = open.into_iter().map(|category| Ranked {
                key: category.id.to_string(),
                name: BarName::Text(category.name),
                amount: category.amount,
            });
            let notes = left_out_of_payable(reader).await?;
            bars_chart(amounts.collect(), None, notes, true)
        }
        ReadyChart::GrainTradesByMonth(grain) => {
            let quantity = month_figures::traded_sacks;
            grain_trades(
                reader,
                actor,
                grain,
                Unit::Sack,
                Vec::new(),
                quantity,
                quantity,
            )
            .await
        }
        ReadyChart::GrainTradeValuesByMonth(grain) => {
            let value = month_figures::traded_value;
            let notes = vec![Note::OnlyPriced];
            grain_trades(reader, actor, grain, Unit::Brl, notes, value, value).await
        }
        ReadyChart::GrainAveragePricesByMonth(grain) => {
            grain_trades(
                reader,
                actor,
                grain,
                Unit::BrlPerSack,
                vec![Note::OnlyPriced],
                month_figures::purchase_price,
                month_figures::sale_price,
            )
            .await
        }
        ReadyChart::FarmSalesByMonth(grain) => {
            let chosen = chosen_grain(reader, actor, grain.product_id, grain.harvest).await?;
            let window = MonthWindow::ending(reader.today(), grain.months);
            let months =
                month_figures::trades(reader, grain.product_id, grain.harvest, window).await?;
            let sold = months
                .iter()
                .map(|month| month_figures::traded_sacks(month.sold));
            Ok(Chart {
                chosen,
                ..drawn_columns(
                    past_months(window, reader.today()),
                    vec![Note::FarmOwnStock],
                    Unit::Sack,
                    vec![(SeriesKey::Sold, sold.collect())],
                )
            })
        }
        ReadyChart::OwnStockByMonth(grain) => {
            let notes = vec![Note::CompanyStock];
            stock_by_month(reader, actor, grain, StockOwner::Company, notes).await
        }
        ReadyChart::ThirdPartyStockByMonth(grain) => {
            let notes = vec![Note::TodaysShareholders];
            stock_by_month(reader, actor, grain, StockOwner::ThirdParties, notes).await
        }
        ReadyChart::BoardPriceByMonth { months, product_id } => {
            let chosen = chosen_grain(reader, actor, product_id, None).await?;
            let window = MonthWindow::ending(reader.today(), months);
            let points = month_figures::board_prices(reader, product_id, window).await?;
            Ok(Chart {
                chosen,
                ..drawn_columns(
                    past_months(window, reader.today()),
                    Vec::new(),
                    Unit::BrlPerSack,
                    vec![(SeriesKey::Price, points)],
                )
            })
        }
        ReadyChart::StockByProduct => {
            let products = stock_of_products(reader, actor).await?;
            let notes = vec![Note::CompanyStock];
            ranked_chart(products, SACKS, None, notes, Totals::DoNotAddUp)
        }
        ReadyChart::StockByHarvest { product_id } => {
            let chosen = chosen_grain(reader, actor, product_id, None).await?;
            let stock = reader.grain_stock().await?;
            let harvests = stock
                .into_iter()
                .filter(|stock| stock.product_id == product_id)
                .map(|stock| match stock.harvest {
                    Some((id, name)) => Ranked {
                        key: id.to_string(),
                        name: named(actor, "harvest:read", name),
                        amount: stock.quantity,
                    },
                    None => Ranked {
                        key: NO_HARVEST.to_string(),
                        name: BarName::NoHarvest,
                        amount: stock.quantity,
                    },
                })
                .collect();
            let notes = vec![Note::CompanyStock];
            Ok(Chart {
                chosen,
                ..ranked_chart(harvests, SACKS, None, notes, Totals::All)?
            })
        }
        ReadyChart::StockAtBoardPrice => stock_at_board_price(reader, actor).await,
        ReadyChart::PurchasesByProducer { product_id, period } => {
            let chosen = chosen_grain(reader, actor, product_id, None).await?;
            let window = MonthWindow::of(reader.today(), period);
            let bought = reader.bought_by_producer(product_id, window).await?;
            let amounts = by_partner(reader, bought).await?;
            Ok(Chart {
                chosen,
                ..ranked_chart(amounts, SACKS, Some(window), Vec::new(), Totals::All)?
            })
        }
        ReadyChart::SalesByBuyer { product_id, period } => {
            let chosen = chosen_grain(reader, actor, product_id, None).await?;
            let window = MonthWindow::of(reader.today(), period);
            let sold = reader.sold_by_buyer(product_id, window).await?;
            let amounts = by_partner(reader, sold).await?;
            let notes = match kind {
                CompanyKind::Farm => vec![Note::FarmOwnStock],
                CompanyKind::GrainMerchant => Vec::new(),
            };
            Ok(Chart {
                chosen,
                ..ranked_chart(amounts, SACKS, Some(window), notes, Totals::All)?
            })
        }
        ReadyChart::ScaleMovementByMonth { months, product_id } => {
            let chosen = chosen_grain(reader, actor, product_id, None).await?;
            let window = MonthWindow::ending(reader.today(), months);
            let (inbound, outbound) = month_figures::weighed(reader, product_id, window).await?;
            let series = vec![
                (SeriesKey::WeighedIn, inbound),
                (SeriesKey::WeighedOut, outbound),
            ];
            let columns = past_months(window, reader.today());
            Ok(Chart {
                chosen,
                ..drawn_columns(columns, Vec::new(), Unit::Sack, series)
            })
        }
        ReadyChart::GrainLossesByMonth(grain) => {
            let chosen = chosen_grain(reader, actor, grain.product_id, grain.harvest).await?;
            let window = MonthWindow::ending(reader.today(), grain.months);
            let lost = month_figures::lost(reader, grain.product_id, grain.harvest, window).await?;
            let series = vec![(SeriesKey::Lost, lost)];
            let columns = past_months(window, reader.today());
            Ok(Chart {
                chosen,
                ..drawn_columns(columns, vec![Note::CompanyStock], Unit::Sack, series)
            })
        }
        ReadyChart::InputPurchasesByMonth { months } => {
            let window = MonthWindow::ending(reader.today(), months);
            let bought = month_figures::input_purchases(reader, window).await?;
            let series = vec![(SeriesKey::Inputs, bought)];
            let columns = past_months(window, reader.today());
            Ok(drawn_columns(columns, Vec::new(), Unit::Brl, series))
        }
        ReadyChart::HarvestedByMonth {
            crop,
            harvest,
            months,
        } => {
            let (harvest, harvest_ids) = match harvest {
                Some(id) => (
                    Some(chosen_harvest(reader, actor, id, Some(crop.as_str())).await?),
                    vec![id],
                ),
                None => (None, reader.harvests_of_crop(crop.as_str()).await?),
            };
            let window = MonthWindow::ending(reader.today(), months);
            let harvested = month_figures::harvested(reader, &harvest_ids, window).await?;
            let series = vec![(SeriesKey::Harvested, harvested)];
            let columns = past_months(window, reader.today());
            Ok(Chart {
                chosen: Chosen {
                    product: None,
                    harvest,
                },
                ..drawn_columns(columns, Vec::new(), Unit::Sack, series)
            })
        }
        ReadyChart::FieldCostPerHectare { harvest } => {
            let chosen = Chosen {
                product: None,
                harvest: Some(chosen_harvest(reader, actor, harvest, None).await?),
            };
            let plantings = reader.planting_costs(harvest).await?;
            let ids: Vec<Uuid> = plantings
                .iter()
                .map(|planting| planting.planting_id)
                .collect();
            let expenses = reader.planting_expenses(&ids).await?;
            let costs = plantings
                .into_iter()
                .map(|planting| {
                    let expenses = expenses.get(&planting.planting_id).copied();
                    let cost =
                        total([planting.applications, expenses.unwrap_or_default()].into_iter())?;
                    Ok(FieldBar {
                        planting_id: planting.planting_id,
                        field: planting.field_name,
                        property: planting.property_name,
                        amount: cents_per_hectare(cost, planting.planted_area_m2.into())
                            .ok_or(CardState::TooLarge)?,
                    })
                })
                .collect::<Result<_, CardState>>()?;
            Ok(Chart {
                chosen,
                ..field_chart(costs, MONEY_PER_HECTARE)?
            })
        }
        ReadyChart::WithdrawalsByMonth(grain) => withdrawals(reader, actor, grain).await,
        ReadyChart::FieldYieldPerHectare { harvest } => {
            let chosen = Chosen {
                product: None,
                harvest: Some(chosen_harvest(reader, actor, harvest, None).await?),
            };
            let yields = reader
                .planting_yields(harvest)
                .await?
                .into_iter()
                .map(|planting| {
                    let area = planting.planted_area_m2.into();
                    Ok(FieldBar {
                        planting_id: planting.planting_id,
                        field: planting.field_name,
                        property: planting.property_name,
                        amount: sack_hundredths_per_hectare(planting.final_grams, area)
                            .ok_or(CardState::TooLarge)?,
                    })
                })
                .collect::<Result<_, CardState>>()?;
            Ok(Chart {
                chosen,
                ..field_chart(yields, SACKS_PER_HECTARE)?
            })
        }
    }
}

/// The harvest's name; one of another crop than the asked is not found.
async fn chosen_harvest(
    reader: &mut SourceReader,
    actor: &Actor,
    id: Uuid,
    crop: Option<&str>,
) -> Result<BarName, CardState> {
    reader.load_harvests(vec![id]).await;
    let harvest = reader
        .harvest(id)?
        .filter(|harvest| crop.is_none_or(|crop| harvest.crop == crop))
        .ok_or(CardState::Unavailable(Unavailable::NotFound))?;
    Ok(named(actor, "harvest:read", harvest.name.clone()))
}

/// Adds the property to the fields whose name repeats among the bars drawn.
fn tell_apart(bars: &mut [Bar], properties: &HashMap<String, String>) {
    let repeats: Vec<bool> = bars
        .iter()
        .map(|bar| bars.iter().filter(|other| other.name == bar.name).count() > 1)
        .collect();
    for (bar, repeats) in bars.iter_mut().zip(repeats) {
        if repeats
            && let BarName::Text(name) = &mut bar.name
            && let Some(property) = properties.get(&bar.key)
        {
            name.push_str(" · ");
            name.push_str(property);
        }
    }
}

struct FieldBar {
    planting_id: Uuid,
    field: String,
    property: Option<String>,
    amount: i128,
}

/// The ratios of the fields of a harvest, which don't add up.
fn field_chart(fields: Vec<FieldBar>, scale: Scale) -> Result<Chart, CardState> {
    let mut properties = HashMap::new();
    let mut ranked = Vec::with_capacity(fields.len());
    for field in fields {
        let key = field.planting_id.to_string();
        let property = field.property;
        properties.insert(
            key.clone(),
            property.unwrap_or_else(|| "Sem propriedade".to_string()),
        );
        ranked.push(Ranked {
            key,
            name: BarName::Text(field.field),
            amount: field.amount,
        });
    }
    let mut chart = ranked_chart(ranked, scale, None, Vec::new(), Totals::DoNotAddUp)?;
    if let Drawing::Bars { bars, .. } = &mut chart.drawing {
        tell_apart(bars, &properties);
    }
    Ok(chart)
}

async fn withdrawals(
    reader: &mut SourceReader,
    actor: &Actor,
    grain: GrainMonths,
) -> Result<Chart, CardState> {
    let chosen = chosen_grain(reader, actor, grain.product_id, grain.harvest).await?;
    let window = MonthWindow::ending(reader.today(), grain.months);
    let withdrawn =
        month_figures::withdrawn(reader, grain.product_id, grain.harvest, window).await?;
    let columns = past_months(window, reader.today());
    let series = vec![(SeriesKey::Withdrawn, withdrawn)];
    Ok(Chart {
        chosen,
        ..drawn_columns(columns, Vec::new(), Unit::Sack, series)
    })
}

/// Rounded half up to the cent once, as the harvest comparison does.
fn cents_per_hectare(cents: i128, area_m2: i128) -> Option<i128> {
    half_up(cents.checked_mul(SQUARE_METERS)?, area_m2)
}

/// The same rounding, to the hundredth of a saca.
fn sack_hundredths_per_hectare(grams: i128, area_m2: i128) -> Option<i128> {
    half_up(
        grams.checked_mul(SQUARE_METERS)?.checked_mul(100)?,
        area_m2.checked_mul(GRAMS_PER_SACK)?,
    )
}

fn half_up(dividend: i128, divisor: i128) -> Option<i128> {
    dividend
        .checked_mul(2)?
        .checked_add(divisor)?
        .checked_div(divisor.checked_mul(2)?)
}

fn named(actor: &Actor, permission: &str, name: String) -> BarName {
    if actor.has(permission) {
        BarName::Text(name)
    } else {
        BarName::Hidden
    }
}

/// Checks that the product is a grain and that the harvest is of its crop, and names them.
async fn chosen_grain(
    reader: &mut SourceReader,
    actor: &Actor,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
) -> Result<Chosen, CardState> {
    let not_found = CardState::Unavailable(Unavailable::NotFound);
    reader.load_products(vec![product_id]).await;
    let product = reader.products()?.get(&product_id).cloned();
    let Some((name, crop)) = product.and_then(|product| Some((product.name, product.crop?))) else {
        return Err(not_found);
    };
    let harvest = match harvest_id {
        Some(id) => Some(chosen_harvest(reader, actor, id, Some(&crop)).await?),
        None => None,
    };
    Ok(Chosen {
        product: Some(named(actor, "product:read", name)),
        harvest,
    })
}

async fn grain_trades(
    reader: &mut SourceReader,
    actor: &Actor,
    grain: GrainMonths,
    unit: Unit,
    notes: Vec<Note>,
    bought: fn(Traded) -> Point,
    sold: fn(Traded) -> Point,
) -> Result<Chart, CardState> {
    let chosen = chosen_grain(reader, actor, grain.product_id, grain.harvest).await?;
    let window = MonthWindow::ending(reader.today(), grain.months);
    let months = month_figures::trades(reader, grain.product_id, grain.harvest, window).await?;
    let bought = months.iter().map(|month| bought(month.bought)).collect();
    let sold = months.iter().map(|month| sold(month.sold)).collect();
    Ok(Chart {
        chosen,
        ..drawn_columns(
            past_months(window, reader.today()),
            notes,
            unit,
            vec![(SeriesKey::Bought, bought), (SeriesKey::Sold, sold)],
        )
    })
}

async fn stock_by_month(
    reader: &mut SourceReader,
    actor: &Actor,
    grain: GrainMonths,
    owner: StockOwner,
    notes: Vec<Note>,
) -> Result<Chart, CardState> {
    let chosen = chosen_grain(reader, actor, grain.product_id, grain.harvest).await?;
    let window = MonthWindow::ending(reader.today(), grain.months);
    let stock =
        month_figures::stock(reader, owner, grain.product_id, grain.harvest, window).await?;
    let points = stock
        .into_iter()
        .map(|grams| -> Point { Ok(sacks(grams)?) })
        .collect();
    Ok(Chart {
        chosen,
        ..drawn_columns(
            past_months(window, reader.today()),
            notes,
            Unit::Sack,
            vec![(SeriesKey::Stock, points)],
        )
    })
}

/// The grams of each grain product, every harvest and none together.
async fn stock_of_products(
    reader: &mut SourceReader,
    actor: &Actor,
) -> Result<Vec<Ranked>, CardState> {
    let mut products: BTreeMap<Uuid, (String, Cents)> = BTreeMap::new();
    for stock in reader.grain_stock().await? {
        let (_, quantity) = products
            .entry(stock.product_id)
            .or_insert((stock.product, Ok(0)));
        *quantity = sum([*quantity, Ok(stock.quantity)]);
    }
    products
        .into_iter()
        .filter(|(_, (_, quantity))| *quantity != Ok(0))
        .map(|(id, (name, quantity))| {
            Ok(Ranked {
                key: id.to_string(),
                name: named(actor, "product:read", name),
                amount: quantity.map_err(|_| CardState::TooLarge)?,
            })
        })
        .collect()
}

async fn stock_at_board_price(
    reader: &mut SourceReader,
    actor: &Actor,
) -> Result<Chart, CardState> {
    let stock = stock_of_products(reader, actor).await?;
    let ids: Vec<Uuid> = stock
        .iter()
        .filter_map(|product| product.key.parse().ok())
        .collect();
    let prices = if ids.is_empty() {
        HashMap::new()
    } else {
        reader.board_prices_of(&ids).await?
    };
    let mut priced = Vec::new();
    let mut unpriced = Vec::new();
    for (id, product) in ids.iter().zip(stock) {
        match prices.get(id) {
            Some(price) => priced.push(Ranked {
                amount: product
                    .amount
                    .checked_mul(i128::from(*price))
                    .ok_or(CardState::TooLarge)?,
                ..product
            }),
            None => unpriced.push(product.name),
        }
    }
    unpriced.sort_by(|one, other| bar_text(one).cmp(bar_text(other)));
    let notes = vec![Note::CompanyStock];
    let mut chart = ranked_chart(priced, GRAM_CENTS, None, notes, Totals::All)?;
    if let Drawing::Bars { without_price, .. } = &mut chart.drawing {
        *without_price = unpriced;
    }
    Ok(chart)
}

fn accounts_note(account_id: Option<Uuid>) -> Note {
    match account_id {
        Some(_) => Note::OneAccount,
        None => Note::TransfersLeftOut,
    }
}

pub fn past_months(window: MonthWindow, today: NaiveDate) -> Vec<Column> {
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
    let mut payroll = read
        .iter()
        .flat_map(|category| &category.amounts)
        .filter(|amount| amount.payroll)
        .map(|amount| amount.amount)
        .peekable();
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
    let sees_payroll = reads_payroll(actor);
    let points = month_figures::expenses(reader, window, sees_payroll).await?;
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
    let category = month_figures::category(reader, actor, category_id, window).await?;
    let left_out = (!category.is_payroll).then_some(Note::PayrollLeftOut);
    Ok(columns_chart(
        past_months(window, reader.today()),
        left_out
            .into_iter()
            .chain([Note::OffsetsIncluded])
            .collect(),
        [(SeriesKey::Category, category.months)],
    ))
}

/// A bill has no supplier and no category. Said only to a company with a credit card.
async fn left_out_of_payable(reader: &mut SourceReader) -> Result<Vec<Note>, CardState> {
    let mut notes = vec![Note::PayrollLeftOut];
    if reader.has_credit_card().await? {
        notes.push(Note::CardBillsLeftOut);
    }
    Ok(notes)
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
        .filter(|category| category.amounts.iter().any(|amount| counts(amount, false)))
        .map(|category| {
            let amounts = category.amounts.iter();
            let counted = amounts.filter(|amount| counts(amount, false));
            Ok(Ranked {
                key: category.id.to_string(),
                name: BarName::Text(category.name.clone()),
                amount: total(counted.map(|amount| amount.amount))?,
            })
        })
        .collect()
}

/// How the whole amounts of the bars become the value shown.
#[derive(Clone, Copy)]
struct Scale {
    unit: Unit,
    divisor: i128,
}

const MONEY: Scale = Scale {
    unit: Unit::Brl,
    divisor: CENTS,
};
const MONEY_PER_HECTARE: Scale = Scale {
    unit: Unit::BrlPerHectare,
    divisor: CENTS,
};
const SACKS_PER_HECTARE: Scale = Scale {
    unit: Unit::SackPerHectare,
    divisor: 100,
};
const SACKS: Scale = Scale {
    unit: Unit::Sack,
    divisor: GRAMS_PER_SACK,
};
/// Grams times the cents of a sack.
const GRAM_CENTS: Scale = Scale {
    unit: Unit::Brl,
    divisor: 6_000_000,
};

impl Scale {
    fn shown(self, amount: i128) -> Result<String, ArithmeticError> {
        CardFormat::Auto.shown(Amount::fraction(amount, self.divisor)?, self.unit)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Totals {
    All,
    WithoutPersonnel,
    DoNotAddUp,
}

fn bars_chart(
    amounts: Vec<Ranked>,
    period: Option<MonthWindow>,
    notes: Vec<Note>,
    without_personnel: bool,
) -> Result<Chart, CardState> {
    let totals = if without_personnel {
        Totals::WithoutPersonnel
    } else {
        Totals::All
    };
    ranked_chart(amounts, MONEY, period, notes, totals)
}

fn ranked_chart(
    mut amounts: Vec<Ranked>,
    scale: Scale,
    period: Option<MonthWindow>,
    notes: Vec<Note>,
    totals: Totals,
) -> Result<Chart, CardState> {
    amounts.sort_by(|one, other| {
        let size = |ranked: &Ranked| ranked.amount.unsigned_abs();
        size(other)
            .cmp(&size(one))
            .then_with(|| bar_text(&one.name).cmp(bar_text(&other.name)))
            .then_with(|| one.key.cmp(&other.key))
    });
    let adds_up = totals != Totals::DoNotAddUp;
    let shown = if adds_up {
        bars_drawn(amounts.len())
    } else {
        amounts.len().min(MAX_BARS)
    };
    let sum_of = |ranked: &[Ranked]| total(ranked.iter().map(|ranked| ranked.amount));
    let whole = if adds_up {
        Some(Total {
            without_personnel: totals == Totals::WithoutPersonnel,
            value: scale.shown(sum_of(&amounts)?)?,
        })
    } else {
        None
    };
    let hidden = amounts.split_off(shown);
    let rest = if adds_up && !hidden.is_empty() {
        Some(Rest {
            count: hidden.len(),
            value: scale.shown(sum_of(&hidden)?)?,
        })
    } else {
        None
    };
    let is_zero = amounts.iter().all(|ranked| ranked.amount == 0);
    let bars = amounts
        .into_iter()
        .map(|ranked| {
            Ok(Bar {
                key: ranked.key,
                name: ranked.name,
                value: scale.shown(ranked.amount)?,
            })
        })
        .collect::<Result<_, ArithmeticError>>()?;
    Ok(Chart {
        unit: scale.unit,
        chosen: Chosen::default(),
        empty: is_zero,
        notes,
        drawing: Drawing::Bars {
            period: period.map(|window| Dates {
                from: window.from,
                to: window.last_day(),
            }),
            bars,
            rest,
            total: whole,
            left_out: if adds_up { 0 } else { hidden.len() },
            without_price: Vec::new(),
        },
    })
}

fn bar_text(name: &BarName) -> &str {
    match name {
        BarName::Text(text) => text,
        BarName::Personnel => "Pessoal",
        BarName::NoHarvest => "Sem safra",
        BarName::NoPartner | BarName::RemovedPartner | BarName::Hidden => "",
    }
}

fn columns_chart<const N: usize>(
    columns: Vec<Column>,
    notes: Vec<Note>,
    series: [(SeriesKey, Vec<Cents>); N],
) -> Chart {
    let amounts = |points: Vec<Cents>| -> Vec<Point> {
        let amount = |point: Cents| -> Point { Ok(money(point?)?) };
        points.into_iter().map(amount).collect()
    };
    let series = series
        .into_iter()
        .map(|(key, points)| (key, amounts(points)));
    drawn_columns(columns, notes, Unit::Brl, series.collect())
}

fn drawn_columns(
    columns: Vec<Column>,
    notes: Vec<Note>,
    unit: Unit,
    series: Vec<(SeriesKey, Vec<Point>)>,
) -> Chart {
    let zero = Amount::integer(0);
    let empty = series
        .iter()
        .flat_map(|(_, points)| points)
        .all(|point| match point {
            Ok(amount) => Ok(*amount) == zero,
            Err(missing) => !matches!(missing, Missing::DivisionByZero | Missing::TooLarge),
        });
    let shown =
        |point: Point| -> Result<String, Missing> { Ok(CardFormat::Auto.shown(point?, unit)?) };
    Chart {
        unit,
        chosen: Chosen::default(),
        empty,
        notes,
        drawing: Drawing::Columns {
            columns,
            series: series
                .into_iter()
                .map(|(key, points)| Series {
                    key,
                    points: points.into_iter().map(shown).collect(),
                })
                .collect(),
        },
    }
}

fn each(months: &[AccountMonth], figure: impl Fn(&AccountMonth) -> Cents) -> Vec<Cents> {
    months.iter().map(figure).collect()
}

fn total(amounts: impl Iterator<Item = i128>) -> Result<i128, CardState> {
    sum(amounts.map(Ok)).map_err(|_| CardState::TooLarge)
}

#[cfg(test)]
mod tests;
