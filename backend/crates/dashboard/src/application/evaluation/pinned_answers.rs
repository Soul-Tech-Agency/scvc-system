//! What each ready-made chart and the history answer to a company with two grains and several
//! harvests, written before the figures by month had one place.

use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;
use tokio::time::Instant;
use uuid::Uuid;

use super::card_value::{CardState, Shown};
use super::chart::{BarName, Chart, Column, Drawing};
use super::chart_evaluator::evaluate_chart;
use super::history::{History, evaluate_history};
use super::reader::SourceReader;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::ports::fakes::Figures;
use crate::application::ports::field_figures::{PlantingCost, PlantingYield};
use crate::application::ports::finance_figures::{
    AccountBalance, AccountMonth, AccountMonths, CategoryAmount, CategoryKind, CategoryMonths,
    CategoryOpen, MonthAmount, OpenByDue, OpenSchedule, OpenSide, PartnerAmount, Position, Traded,
    TradesOfMonth, WithdrawnMonth,
};
use crate::application::ports::stock_figures::GrainStock;
use crate::application::ports::weighing_figures::WeighedMonth;
use crate::application::usecases::fixtures::{SACK, World, card, layout, metric, op};
use crate::enterprise::value_objects::brasilia::brasilia_date;
use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::ready_chart::{ChartPeriod, GrainMonths, Months, ReadyChart};

const SIX: Months = Months::Six;
const PAST: &str = "06 07 08 09 10 11*";
const PERIOD: &str = "2026-11-01 to 2026-11-30";

fn moment() -> DateTime<Utc> {
    "2026-11-26T17:32:00Z".parse().unwrap()
}

fn month(text: &str) -> NaiveDate {
    format!("{text}-01").parse().unwrap()
}

async fn reader(world: &World) -> SourceReader {
    let session = world.sources.open(moment()).await.unwrap();
    let today = brasilia_date(moment());
    SourceReader::new(session, world.company_id, today, Instant::now())
}

async fn answer(world: &World, actor: &Actor, chart: ReadyChart) -> Result<Vec<String>, CardState> {
    let kind = [CompanyKind::GrainMerchant, CompanyKind::Farm]
        .into_iter()
        .find(|kind| chart.id().served_to(*kind))
        .unwrap();
    let mut reader = reader(world).await;
    evaluate_chart(&mut reader, actor, kind, &chart)
        .await
        .map(|chart| told(&chart))
}

async fn owner_reads(world: &World, chart: ReadyChart) -> Vec<String> {
    answer(world, &world.owner(), chart).await.unwrap()
}

fn name(name: &BarName) -> String {
    match name {
        BarName::Text(text) => text.clone(),
        other => format!("{other:?}"),
    }
}

/// Every field of the chart but the ids of its bars.
fn told(chart: &Chart) -> Vec<String> {
    let mut lines = vec![format!("{:?} {:?}", chart.unit, chart.notes)];
    lines.extend(chart.chosen.product.iter().map(name));
    lines.extend(chart.chosen.harvest.iter().map(name));
    if chart.empty {
        lines.push("empty".to_string());
    }
    match &chart.drawing {
        Drawing::Columns { columns, series } => {
            let columns: Vec<String> = columns
                .iter()
                .map(|column| match column {
                    Column::Month { month, in_progress } => {
                        let mark = if *in_progress { "*" } else { "" };
                        format!("{}{mark}", month.format("%m"))
                    }
                    other => format!("{other:?}"),
                })
                .collect();
            lines.push(columns.join(" "));
            lines.extend(series.iter().map(|series| {
                let points: Vec<String> = series
                    .points
                    .iter()
                    .map(|point| match point {
                        Ok(value) => value.clone(),
                        Err(missing) => format!("{missing:?}"),
                    })
                    .collect();
                format!("{:?} {}", series.key, points.join(" "))
            }));
        }
        Drawing::Bars {
            period,
            bars,
            rest,
            total,
            left_out,
            without_price,
        } => {
            lines.extend(
                period
                    .iter()
                    .map(|dates| format!("{} to {}", dates.from, dates.to)),
            );
            lines.extend(
                bars.iter()
                    .map(|bar| format!("{} {}", name(&bar.name), bar.value)),
            );
            lines.extend(
                rest.iter()
                    .map(|rest| format!("rest {} {}", rest.count, rest.value)),
            );
            lines.extend(total.iter().map(|total| {
                let part = if total.without_personnel {
                    "total without personnel"
                } else {
                    "total"
                };
                format!("{part} {}", total.value)
            }));
            if *left_out > 0 {
                lines.push(format!("left out {left_out}"));
            }
            lines.extend(
                without_price
                    .iter()
                    .map(|product| format!("without price {}", name(product))),
            );
        }
    }
    lines
}

fn amounts(months: &[(&str, bool, i128)]) -> Vec<CategoryAmount> {
    months
        .iter()
        .map(|(on, payroll, amount)| CategoryAmount {
            month: month(on),
            payroll: *payroll,
            amount: *amount,
        })
        .collect()
}

fn category(name: &str, months: &[(&str, bool, i128)]) -> CategoryMonths {
    CategoryMonths {
        id: Uuid::now_v7(),
        name: name.to_string(),
        is_payroll: false,
        outside: false,
        amounts: amounts(months),
    }
}

/// The figures of one grain in one harvest, told apart by `n`.
fn grain(n: i128, partner: Uuid, undone: [Uuid; 2]) -> Figures {
    let traded = |quantity, priced_quantity, priced_value| Traded {
        quantity,
        priced_quantity,
        priced_value,
    };
    let withdrawn = |undone_movement, sacks| WithdrawnMonth {
        month: month("2026-10"),
        undone_movement,
        quantity: sacks * SACK,
    };
    Figures {
        trades: vec![
            TradesOfMonth {
                month: month("2026-10"),
                trades: Position {
                    bought: traded(100 * n * SACK, 50 * n * SACK, 50 * n * (100 + n) * 100),
                    sold: Traded::default(),
                },
            },
            TradesOfMonth {
                month: month("2026-11"),
                trades: Position {
                    bought: Traded::default(),
                    sold: traded(10 * n * SACK, 0, 0),
                },
            },
        ],
        stock_months: [n, 0, 0, 0, 2 * n, 3 * n].map(|sacks| sacks * SACK).into(),
        board_months: vec![None, None, None, None, i64::try_from(11_000 + n).ok(), None],
        weighed: vec![WeighedMonth {
            month: month("2026-10"),
            inbound: 7 * n * SACK,
            outbound: n * SACK + SACK / 2,
        }],
        losses: vec![MonthAmount {
            month: month("2026-11"),
            amount: n * SACK,
        }],
        withdrawn: vec![
            withdrawn(None, 30 * n),
            withdrawn(Some(undone[0]), 5 * n),
            withdrawn(Some(undone[1]), 4),
        ],
        bought_by_producer: vec![PartnerAmount {
            partner_id: Some(partner),
            amount: 11 * n * SACK,
        }],
        sold_by_buyer: vec![PartnerAmount {
            partner_id: None,
            amount: 2 * n * SACK,
        }],
        ..Figures::default()
    }
}

struct Company {
    world: World,
    diesel: Uuid,
    salaries: Uuid,
    withheld: Uuid,
}

fn company() -> Company {
    let world = World::new();
    let partner = Uuid::now_v7();
    let undone = [Uuid::now_v7(), Uuid::now_v7()];
    let diesel = category(
        "Diesel",
        &[
            ("2026-10", false, 10_000),
            ("2026-11", false, 2_000),
            ("2026-11", true, 500),
        ],
    );
    let salaries = CategoryMonths {
        is_payroll: true,
        ..category(
            "Salários",
            &[("2026-10", true, 8_000), ("2026-11", true, 9_000)],
        )
    };
    let withheld = CategoryMonths {
        outside: true,
        ..category(
            "Funrural",
            &[("2026-11", false, 700), ("2026-11", true, 300)],
        )
    };
    let company = Company {
        diesel: diesel.id,
        salaries: salaries.id,
        withheld: withheld.id,
        world,
    };
    let world = &company.world;
    let account = |on: &str, money_in, money_out, balance| AccountMonth {
        month: month(on),
        money_in,
        money_out,
        balance,
    };
    let stock = |product_id, product: &str, harvest: Option<(Uuid, &str)>, sacks| GrainStock {
        product_id,
        product: product.to_string(),
        harvest: harvest.map(|(id, name)| (id, name.to_string())),
        quantity: sacks * SACK,
    };
    let of_partner = |partner_id, amount| PartnerAmount { partner_id, amount };
    let planting_id = Uuid::now_v7();
    world.sources.change(|figures| {
        figures.account_months = Some(AccountMonths {
            months: vec![
                account("2026-07", 100_000, 40_000, None),
                account("2026-10", 50_000, 80_000, Some(120_000)),
                account("2026-11", 1, 0, Some(-500)),
            ],
            dated_ahead: true,
        });
        figures.account_balances = [("Caixa", 1_000), ("Banco", -3_000)]
            .map(|(name, balance)| AccountBalance {
                id: Uuid::now_v7(),
                name: name.to_string(),
                balance,
            })
            .into();
        figures.open_by_due = OpenByDue {
            receivable: OpenSchedule {
                overdue_to_30_days: 10_000,
                by_month: [(month("2026-12"), 20_000), (month("2027-03"), 5_000)].into(),
                later: 1_000,
                ..OpenSchedule::default()
            },
            payable: OpenSchedule {
                overdue_31_to_60_days: 3_000,
                overdue_over_90_days: 4_000,
                by_month: [(month("2026-11"), 7_000)].into(),
                later: 500,
                ..OpenSchedule::default()
            },
        };
        figures.categories = vec![
            (CategoryKind::Expense, diesel),
            (CategoryKind::Expense, salaries),
            (CategoryKind::Expense, withheld),
            (
                CategoryKind::Income,
                category("Venda", &[("2026-10", false, 40_000)]),
            ),
        ];
        figures.partner_names = [(partner, "Posto".to_string())].into();
        figures.paid_by_partner = vec![
            of_partner(Some(partner), 5_000),
            of_partner(None, 2_000),
            of_partner(Some(Uuid::now_v7()), 1_000),
        ];
        figures.open_by_partner = vec![
            (OpenSide::ToReceive, of_partner(Some(partner), 900)),
            (OpenSide::ToPay, of_partner(Some(partner), 800)),
        ];
        figures.payable_by_category = vec![CategoryOpen {
            id: Uuid::now_v7(),
            name: "Diesel".to_string(),
            amount: 600,
        }];
        figures.grain_stock = vec![
            stock(
                world.soy,
                "Soja",
                Some((world.soy_harvest, "Soja atual")),
                40,
            ),
            stock(
                world.soy,
                "Soja",
                Some((world.old_soy_harvest, "Soja antiga")),
                10,
            ),
            stock(world.soy, "Soja", None, 5),
            stock(
                world.corn,
                "Milho",
                Some((world.corn_first, "Milho verão")),
                70,
            ),
        ];
        figures.input_purchases = vec![MonthAmount {
            month: month("2026-06"),
            amount: 1_234_567,
        }];
        figures.harvested = vec![MonthAmount {
            month: month("2026-10"),
            amount: 100 * SACK + SACK / 2,
        }];
        figures.planting_costs = vec![PlantingCost {
            planting_id,
            field_name: "Talhão A".to_string(),
            property_name: None,
            planted_area_m2: 20_000,
            applications: 1_000,
        }];
        figures.planting_expenses = [(planting_id, 3_000)].into();
        figures.planting_yields = vec![PlantingYield {
            planting_id,
            field_name: "Talhão A".to_string(),
            property_name: None,
            planted_area_m2: 10_000,
            final_grams: 50 * SACK,
        }];
        figures.reversed_movements = HashSet::from([undone[1]]);
        figures.grains = grains(world)
            .into_iter()
            .map(|(product_id, harvest, n, _)| ((product_id, harvest), grain(n, partner, undone)))
            .collect();
    });
    company
}

/// Each grain and harvest, its `n`, and the names the chart answers.
fn grains(world: &World) -> [(Uuid, Option<Uuid>, i128, &'static [&'static str]); 5] {
    [
        (world.soy, None, 1, &["Soja"]),
        (
            world.soy,
            Some(world.soy_harvest),
            2,
            &["Soja", "Soja atual"],
        ),
        (
            world.soy,
            Some(world.old_soy_harvest),
            3,
            &["Soja", "Soja antiga"],
        ),
        (world.corn, None, 4, &["Milho"]),
        (
            world.corn,
            Some(world.corn_first),
            5,
            &["Milho", "Milho verão"],
        ),
    ]
}

fn lines(head: &str, chosen: &[&str], drawn: &[String]) -> Vec<String> {
    [head]
        .iter()
        .chain(chosen)
        .map(|line| line.to_string())
        .chain(drawn.iter().cloned())
        .collect()
}

#[tokio::test]
async fn the_charts_of_the_accounts() {
    let Company { world, .. } = company();
    let account_id = None;
    let months = SIX;

    assert_eq!(
        owner_reads(&world, ReadyChart::MoneyInAndOut { months, account_id }).await,
        [
            "Brl [TransfersLeftOut, MoneyDatedAhead]",
            PAST,
            "MoneyIn 0.00 1000.00 0.00 0.00 500.00 0.01",
            "MoneyOut 0.00 400.00 0.00 0.00 800.00 0.00",
        ]
    );
    let one = ReadyChart::AccountBalanceByMonth {
        months,
        account_id: Some(world.account),
    };
    assert_eq!(
        owner_reads(&world, one).await,
        [
            "Brl [OneAccount, MoneyDatedAhead]",
            PAST,
            "Balance NoAccount NoAccount NoAccount NoAccount 1200.00 -5.00",
        ]
    );
    let year = ReadyChart::MoneyLeftByMonth {
        months: Months::Twelve,
        account_id,
    };
    assert_eq!(
        owner_reads(&world, year).await,
        [
            "Brl [NotProfit, TransfersLeftOut, MoneyDatedAhead]",
            "12 01 02 03 04 05 06 07 08 09 10 11*",
            "Left 0.00 0.00 0.00 0.00 0.00 0.00 0.00 600.00 0.00 0.00 -300.00 0.01",
        ]
    );
    assert_eq!(
        owner_reads(&world, ReadyChart::BalanceByAccount).await,
        ["Brl []", "Banco -30.00", "Caixa 10.00", "total -20.00"]
    );
}

#[tokio::test]
async fn the_charts_of_the_open_installments() {
    let Company { world, .. } = company();

    assert_eq!(
        owner_reads(&world, ReadyChart::OpenByDueMonth).await,
        [
            "Brl []",
            "Overdue 11 12 01 02 03 04 Later",
            "ToReceive 100.00 0.00 200.00 0.00 0.00 50.00 0.00 10.00",
            "ToPay 70.00 70.00 0.00 0.00 0.00 0.00 0.00 5.00",
        ]
    );
    assert_eq!(
        owner_reads(&world, ReadyChart::ExpectedCash).await,
        [
            "Brl [ExpectedCash]",
            "11 12 01 02 03 04 Later",
            "Expected 960.00 1160.00 1160.00 1160.00 1210.00 1210.00 1215.00",
        ]
    );
    assert_eq!(
        owner_reads(&world, ReadyChart::OverdueByDelay).await,
        [
            "Brl []",
            "Late(To30) Late(To60) Late(To90) Late(Over90)",
            "ToReceive 100.00 0.00 0.00 0.00",
            "ToPay 0.00 30.00 0.00 40.00",
        ]
    );
}

#[tokio::test]
async fn the_charts_of_the_categories_with_and_without_the_payroll() {
    let Company {
        world,
        diesel,
        salaries,
        withheld,
    } = company();
    let owner = world.owner();
    let member = world.member(&["finance_report:read", "category:read"]);
    let period = ChartPeriod::ThisMonth;
    let months = SIX;
    let of = |category_id| ReadyChart::CategoryByMonth {
        months,
        category_id,
    };
    let diesel_months: &[&str] = &[
        "Brl [PayrollLeftOut, OffsetsIncluded]",
        PAST,
        "Category 0.00 0.00 0.00 0.00 100.00 20.00",
    ];
    let withheld_months: &[&str] = &[
        "Brl [PayrollLeftOut, OffsetsIncluded]",
        PAST,
        "Category 0.00 0.00 0.00 0.00 0.00 7.00",
    ];

    for (actor, chart, expected) in [
        (
            &owner,
            ReadyChart::ExpensesByCategory { period },
            &[
                "Brl [GrainAndWithheldLeftOut, OffsetsIncluded]",
                PERIOD,
                "Personnel 178.00",
                "Diesel 120.00",
                "total 298.00",
            ][..],
        ),
        (
            &member,
            ReadyChart::ExpensesByCategory { period },
            &[
                "Brl [PayrollHidden, GrainAndWithheldLeftOut, OffsetsIncluded]",
                PERIOD,
                "Diesel 120.00",
                "total without personnel 120.00",
            ],
        ),
        (
            &owner,
            ReadyChart::ExpensesByMonth { months },
            &[
                "Brl [GrainAndWithheldLeftOut, OffsetsIncluded]",
                PAST,
                "Expenses 0.00 0.00 0.00 0.00 180.00 118.00",
            ],
        ),
        (
            &member,
            ReadyChart::ExpensesByMonth { months },
            &[
                "Brl [PayrollHidden, GrainAndWithheldLeftOut, OffsetsIncluded]",
                PAST,
                "Expenses 0.00 0.00 0.00 0.00 100.00 20.00",
            ],
        ),
        (&owner, of(diesel), diesel_months),
        (&member, of(diesel), diesel_months),
        (&owner, of(withheld), withheld_months),
        (&member, of(withheld), withheld_months),
        (
            &owner,
            of(salaries),
            &[
                "Brl [OffsetsIncluded]",
                PAST,
                "Category 0.00 0.00 0.00 0.00 80.00 90.00",
            ],
        ),
        (
            &member,
            ReadyChart::IncomeByCategory {
                period: ChartPeriod::LastMonth,
            },
            &[
                "Brl [OffsetsIncluded]",
                "2026-10-01 to 2026-10-31",
                "Venda 400.00",
                "total 400.00",
            ],
        ),
    ] {
        assert_eq!(answer(&world, actor, chart).await.unwrap(), expected);
    }
    assert_eq!(
        answer(&world, &member, of(salaries)).await,
        Err(CardState::NoPermission)
    );
}

#[tokio::test]
async fn the_charts_of_the_partners() {
    let Company { world, .. } = company();
    let year = ReadyChart::PaidBySupplier {
        period: ChartPeriod::ThisYear,
    };

    assert_eq!(
        owner_reads(&world, year).await,
        [
            "Brl [PayrollLeftOut, GrainAndWithheldLeftOut, OffsetsIncluded]",
            "2026-01-01 to 2026-12-31",
            "Posto 50.00",
            "NoPartner 20.00",
            "RemovedPartner 10.00",
            "total without personnel 80.00",
        ]
    );
    assert_eq!(
        owner_reads(&world, ReadyChart::ReceivableByClient).await,
        ["Brl []", "Posto 9.00", "total 9.00"]
    );
    assert_eq!(
        owner_reads(&world, ReadyChart::PayableBySupplier).await,
        [
            "Brl [PayrollLeftOut]",
            "Posto 8.00",
            "total without personnel 8.00",
        ]
    );
    assert_eq!(
        owner_reads(&world, ReadyChart::PayableByCategory).await,
        [
            "Brl [PayrollLeftOut]",
            "Diesel 6.00",
            "total without personnel 6.00",
        ]
    );
}

#[tokio::test]
async fn the_charts_of_each_grain_in_each_harvest() {
    let Company { world, .. } = company();
    for (product_id, harvest, n, chosen) in grains(&world) {
        let grain = GrainMonths {
            product_id,
            harvest,
            months: SIX,
        };
        let past = PAST.to_string();
        let sold = format!("Sold 0.00 0.00 0.00 0.00 0.00 {}.00", 10 * n);
        let stock = format!("Stock {n}.00 0.00 0.00 0.00 {}.00 {}.00", 2 * n, 3 * n);
        for (chart, head, drawn) in [
            (
                ReadyChart::GrainTradesByMonth(grain),
                "Sack []",
                vec![
                    past.clone(),
                    format!("Bought 0.00 0.00 0.00 0.00 {}.00 0.00", 100 * n),
                    sold.clone(),
                ],
            ),
            (
                ReadyChart::GrainTradeValuesByMonth(grain),
                "Brl [OnlyPriced]",
                vec![
                    past.clone(),
                    format!("Bought 0.00 0.00 0.00 0.00 {}.00 0.00", 50 * n * (100 + n)),
                    "Sold 0.00 0.00 0.00 0.00 0.00 0.00".to_string(),
                ],
            ),
            (
                ReadyChart::GrainAveragePricesByMonth(grain),
                "BrlPerSack [OnlyPriced]",
                vec![
                    past.clone(),
                    format!(
                        "Bought NoPricedPurchase NoPricedPurchase NoPricedPurchase \
                         NoPricedPurchase {}.00 NoPricedPurchase",
                        100 + n
                    ),
                    format!("Sold{}", " NoPricedSale".repeat(6)),
                ],
            ),
            (
                ReadyChart::FarmSalesByMonth(grain),
                "Sack [FarmOwnStock]",
                vec![past.clone(), sold],
            ),
            (
                ReadyChart::OwnStockByMonth(grain),
                "Sack [CompanyStock]",
                vec![past.clone(), stock.clone()],
            ),
            (
                ReadyChart::ThirdPartyStockByMonth(grain),
                "Sack [TodaysShareholders]",
                vec![past.clone(), stock],
            ),
            (
                ReadyChart::GrainLossesByMonth(grain),
                "Sack [CompanyStock]",
                vec![
                    past.clone(),
                    format!("Lost 0.00 0.00 0.00 0.00 0.00 {n}.00"),
                ],
            ),
            (
                ReadyChart::WithdrawalsByMonth(grain),
                "Sack []",
                vec![
                    past,
                    format!("Withdrawn 0.00 0.00 0.00 0.00 {}.00 0.00", 35 * n),
                ],
            ),
        ] {
            let expected = lines(head, chosen, &drawn);
            assert_eq!(owner_reads(&world, chart).await, expected, "{chart:?}");
        }
    }
}

#[tokio::test]
async fn the_charts_of_each_grain_in_every_harvest() {
    let Company { world, .. } = company();
    let months = SIX;
    let period = ChartPeriod::ThisMonth;
    let every_harvest = grains(&world)
        .into_iter()
        .filter(|(_, harvest, ..)| harvest.is_none());
    for (product_id, _, n, chosen) in every_harvest {
        for (chart, head, drawn) in [
            (
                ReadyChart::BoardPriceByMonth { months, product_id },
                "BrlPerSack []",
                vec![
                    PAST.to_string(),
                    format!("Price{} 110.0{n} NoBoardPrice", " NoBoardPrice".repeat(4)),
                ],
            ),
            (
                ReadyChart::ScaleMovementByMonth { months, product_id },
                "Sack []",
                vec![
                    PAST.to_string(),
                    format!("WeighedIn 0.00 0.00 0.00 0.00 {}.00 0.00", 7 * n),
                    format!("WeighedOut 0.00 0.00 0.00 0.00 {n}.50 0.00"),
                ],
            ),
            (
                ReadyChart::PurchasesByProducer { product_id, period },
                "Sack []",
                vec![
                    PERIOD.to_string(),
                    format!("Posto {}.00", 11 * n),
                    format!("total {}.00", 11 * n),
                ],
            ),
            (
                ReadyChart::SalesByBuyer { product_id, period },
                "Sack []",
                vec![
                    PERIOD.to_string(),
                    format!("NoPartner {}.00", 2 * n),
                    format!("total {}.00", 2 * n),
                ],
            ),
        ] {
            let expected = lines(head, chosen, &drawn);
            assert_eq!(owner_reads(&world, chart).await, expected, "{chart:?}");
        }
    }
}

#[tokio::test]
async fn the_charts_of_the_stock_now_the_inputs_and_the_fields() {
    let Company { world, .. } = company();
    let harvest = world.soy_harvest;
    let harvested = |harvest| ReadyChart::HarvestedByMonth {
        crop: Crop::parse("soybean").unwrap(),
        harvest,
        months: SIX,
    };
    let harvested_months = "Harvested 0.00 0.00 0.00 0.00 100.50 0.00";

    for (chart, expected) in [
        (
            ReadyChart::StockByProduct,
            &["Sack [CompanyStock]", "Milho 70.00", "Soja 55.00"][..],
        ),
        (
            ReadyChart::StockByHarvest {
                product_id: world.soy,
            },
            &[
                "Sack [CompanyStock]",
                "Soja",
                "Soja atual 40.00",
                "Soja antiga 10.00",
                "NoHarvest 5.00",
                "total 55.00",
            ],
        ),
        (
            ReadyChart::StockAtBoardPrice,
            &[
                "Brl [CompanyStock]",
                "Soja 7177.50",
                "total 7177.50",
                "without price Milho",
            ],
        ),
        (
            ReadyChart::InputPurchasesByMonth { months: SIX },
            &["Brl []", PAST, "Inputs 12345.67 0.00 0.00 0.00 0.00 0.00"],
        ),
        (harvested(None), &["Sack []", PAST, harvested_months]),
        (
            harvested(Some(harvest)),
            &["Sack []", "Soja atual", PAST, harvested_months],
        ),
        (
            ReadyChart::FieldCostPerHectare { harvest },
            &["BrlPerHectare []", "Soja atual", "Talhão A 20.00"],
        ),
        (
            ReadyChart::FieldYieldPerHectare { harvest },
            &["SackPerHectare []", "Soja atual", "Talhão A 50.00"],
        ),
    ] {
        assert_eq!(owner_reads(&world, chart).await, expected, "{chart:?}");
    }
}

#[tokio::test]
async fn a_harvest_without_figures_is_empty_and_never_shows_those_of_another() {
    let Company { world, .. } = company();
    let grain = GrainMonths {
        product_id: world.corn,
        harvest: Some(world.corn_untyped),
        months: SIX,
    };

    assert_eq!(
        owner_reads(&world, ReadyChart::GrainTradesByMonth(grain)).await,
        [
            "Sack []",
            "Milho",
            "Milho sem tipo",
            "empty",
            PAST,
            "Bought 0.00 0.00 0.00 0.00 0.00 0.00",
            "Sold 0.00 0.00 0.00 0.00 0.00 0.00",
        ]
    );
    assert_eq!(
        owner_reads(&world, ReadyChart::OwnStockByMonth(grain)).await,
        [
            "Sack [CompanyStock]",
            "Milho",
            "Milho sem tipo",
            "empty",
            PAST,
            "Stock 0.00 0.00 0.00 0.00 0.00 0.00",
        ]
    );
}

#[tokio::test]
async fn a_sum_too_large_is_a_point_of_a_category_and_the_whole_chart_of_withdrawals() {
    let Company { world, diesel, .. } = company();
    let grain = GrainMonths {
        product_id: world.soy,
        harvest: None,
        months: SIX,
    };
    world.sources.change(|figures| {
        figures.categories[0].1.amounts = amounts(&[
            ("2026-10", false, i128::MAX),
            ("2026-10", false, 1),
            ("2026-11", false, 2_000),
        ]);
        figures.withdrawn = vec![
            WithdrawnMonth {
                month: month("2026-10"),
                undone_movement: None,
                quantity: i128::MAX,
            };
            2
        ];
        figures.grains.clear();
    });
    let category = ReadyChart::CategoryByMonth {
        months: SIX,
        category_id: diesel,
    };

    assert_eq!(
        owner_reads(&world, category).await[2],
        "Category 0.00 0.00 0.00 0.00 TooLarge 20.00"
    );
    assert_eq!(
        answer(
            &world,
            &world.owner(),
            ReadyChart::WithdrawalsByMonth(grain)
        )
        .await,
        Err(CardState::TooLarge)
    );
}

async fn history(world: &World, formula: Value) -> History {
    let board = layout(&[card(formula)]).board();
    let id = *board.keys().next().unwrap();
    let mut reader = reader(world).await;
    let kind = CompanyKind::GrainMerchant;
    evaluate_history(&mut reader, &world.owner(), kind, id, &board)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn the_history_adds_the_figures_of_two_grains_three_harvests_and_two_balances() {
    let Company { world, .. } = company();
    world.sources.change(|figures| {
        figures.board_prices.insert(world.corn, 12_000);
    });
    let stock = |product_id, harvest: Uuid| world.stock(product_id, json!({ "harvest": harvest }));
    let price =
        |product_id: Uuid| metric("finance.board_price", json!({ "product_id": product_id }));
    let balance = |params| metric("finance.account_balance", params);

    for (args, today, expected, comparison) in [
        (
            vec![
                stock(world.soy, world.soy_harvest),
                stock(world.soy, world.old_soy_harvest),
                stock(world.corn, world.corn_first),
            ],
            "127.00",
            ["Sack []", PAST, "Value 10.00 0.00 0.00 0.00 20.00 30.00"],
            ("20.00", "107.00"),
        ),
        (
            vec![price(world.soy), price(world.corn)],
            "250.50",
            [
                "BrlPerSack []",
                PAST,
                "Value NoBoardPrice NoBoardPrice NoBoardPrice NoBoardPrice 220.05 NoBoardPrice",
            ],
            ("220.05", "30.45"),
        ),
        (
            vec![
                balance(json!({})),
                balance(json!({ "account_id": world.account })),
            ],
            "2000.00",
            [
                "Brl [MoneyDatedAhead]",
                PAST,
                "Value NoAccount NoAccount NoAccount NoAccount 2400.00 -10.00",
            ],
            ("2400.00", "-400.00"),
        ),
    ] {
        let history = history(&world, op("add", &args)).await;

        let CardState::Ok { shown, .. } = &history.today.state else {
            unreachable!("{:?}", history.today.state);
        };
        assert_eq!(shown, &Shown::Value(today.to_string()));
        assert_eq!(told(&history.chart), expected);
        let compared = history.comparison.unwrap();
        assert_eq!(compared.month, month("2026-10"));
        assert_eq!(
            (compared.value.as_str(), compared.difference.as_str()),
            comparison
        );
    }
}
