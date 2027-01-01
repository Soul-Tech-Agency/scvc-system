use std::sync::Arc;

use chrono::{DateTime, Utc};
use tokio::time::Instant;

use super::*;
use crate::application::evaluation::card_value::Failure;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::ports::field_figures::{PlantingCost, PlantingYield};
use crate::application::ports::finance_figures::{
    AccountBalance, AccountMonths, CategoryAmount, CategoryOpen, MonthAmount, OpenByDue,
    TradesOfMonth, WithdrawnMonth,
};
use crate::application::ports::stock_figures::GrainStock;
use crate::application::ports::weighing_figures::WeighedMonth;
use crate::application::usecases::fixtures::World;
use crate::enterprise::value_objects::brasilia::brasilia_date;
use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::ready_chart::ChartId;

const SIX: Months = Months::Six;

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn moment() -> DateTime<Utc> {
    "2026-11-26T17:32:00Z".parse().unwrap()
}

fn kind_of(chart: ReadyChart) -> CompanyKind {
    [CompanyKind::GrainMerchant, CompanyKind::Farm]
        .into_iter()
        .find(|kind| chart.id().served_to(*kind))
        .unwrap()
}

async fn evaluated_at(
    world: &World,
    actor: &Actor,
    chart: ReadyChart,
    at: DateTime<Utc>,
) -> Result<Chart, CardState> {
    let sources: Arc<dyn EvaluationSources> = Arc::new(world.sources.clone());
    let session = sources.open(at).await.unwrap();
    let company_id = actor.company_id();
    let mut reader = SourceReader::new(session, company_id, brasilia_date(at), Instant::now());
    evaluate_chart(&mut reader, actor, kind_of(chart), &chart).await
}

async fn evaluated(world: &World, actor: &Actor, chart: ReadyChart) -> Result<Chart, CardState> {
    evaluated_at(world, actor, chart, moment()).await
}

async fn of_owner(world: &World, chart: ReadyChart) -> Chart {
    evaluated(world, &world.owner(), chart).await.unwrap()
}

fn points(chart: &Chart, key: SeriesKey) -> Vec<&str> {
    let Drawing::Columns { columns, series } = &chart.drawing else {
        unreachable!("columns");
    };
    let series = series.iter().find(|series| series.key == key).unwrap();
    assert_eq!(series.points.len(), columns.len());
    series
        .points
        .iter()
        .map(|point| match point {
            Ok(value) => value.as_str(),
            Err(Missing::NoAccount) => "no_account",
            Err(Missing::NoPricedPurchase) => "no_priced_purchase",
            Err(Missing::NoPricedSale) => "no_priced_sale",
            Err(Missing::NoBoardPrice) => "no_board_price",
            Err(Missing::DivisionByZero) => "division_by_zero",
            Err(Missing::TooLarge) => "too_large",
        })
        .collect()
}

fn columns(chart: &Chart) -> &[Column] {
    match &chart.drawing {
        Drawing::Columns { columns, .. } => columns,
        Drawing::Bars { .. } => unreachable!("columns"),
    }
}

fn months(chart: &Chart) -> Vec<(String, bool)> {
    columns(chart)
        .iter()
        .filter_map(|column| match column {
            Column::Month { month, in_progress } => {
                Some((month.format("%Y-%m").to_string(), *in_progress))
            }
            _ => None,
        })
        .collect()
}

struct Bars<'a> {
    period: Option<Dates>,
    bars: Vec<(&'a str, &'a str)>,
    rest: Option<(usize, &'a str)>,
    total: (&'a str, bool),
}

fn bars(chart: &Chart) -> Bars<'_> {
    let Drawing::Bars {
        period,
        bars,
        rest,
        total,
        ..
    } = &chart.drawing
    else {
        unreachable!("bars");
    };
    Bars {
        period: *period,
        bars: bars
            .iter()
            .map(|bar| (bar_text(&bar.name), bar.value.as_str()))
            .collect(),
        rest: rest.as_ref().map(|rest| (rest.count, rest.value.as_str())),
        total: total
            .as_ref()
            .map_or(("", false), |total| (&total.value, total.without_personnel)),
    }
}

fn first_table() -> AccountMonths {
    let month = |month: &str, money_in, money_out, balance| AccountMonth {
        month: day(month),
        money_in,
        money_out,
        balance,
    };
    AccountMonths {
        months: vec![
            month("2026-06-01", 5_000_000, 2_000_000, None),
            month("2026-07-01", 0, 3_000_000, Some(10_000_000)),
            month("2026-09-01", 500_000, 12_000_000, Some(-1_500_000)),
            month("2026-10-01", 12_000_000, 4_500_000, Some(6_000_000)),
            month("2026-11-01", 1_000_000, 0, Some(7_000_000)),
        ],
        dated_ahead: false,
    }
}

fn open_of_ac_32() -> OpenByDue {
    let by_month = |months: &[(&str, i128)]| {
        months
            .iter()
            .map(|(month, amount)| (day(month), *amount))
            .collect()
    };
    OpenByDue {
        receivable: OpenSchedule {
            overdue_to_30_days: 500_000,
            overdue_61_to_90_days: 300_000,
            by_month: by_month(&[
                ("2026-11-01", 1_200_000),
                ("2026-12-01", 3_000_000),
                ("2027-02-01", 1_000_000),
            ]),
            ..OpenSchedule::default()
        },
        payable: OpenSchedule {
            overdue_over_90_days: 500_000,
            by_month: by_month(&[
                ("2026-11-01", 300_000),
                ("2026-12-01", 2_000_000),
                ("2027-01-01", 1_500_000),
            ]),
            later: 4_000_000,
            ..OpenSchedule::default()
        },
    }
}

fn category(name: &str, amounts: &[(&str, bool, i128)]) -> CategoryMonths {
    CategoryMonths {
        id: Uuid::now_v7(),
        name: name.to_string(),
        is_payroll: false,
        outside: false,
        amounts: amounts
            .iter()
            .map(|(month, payroll, amount)| CategoryAmount {
                month: day(month),
                payroll: *payroll,
                amount: *amount,
                encontro: 0,
            })
            .collect(),
    }
}

fn expenses(world: &World, categories: Vec<CategoryMonths>) {
    world.sources.change(|figures| {
        figures.categories = categories
            .into_iter()
            .map(|category| (CategoryKind::Expense, category))
            .collect();
    });
}

fn all_charts(category_id: Uuid, product_id: Uuid, harvest: Uuid) -> [ReadyChart; 34] {
    let grain = GrainMonths {
        product_id,
        harvest: None,
        months: SIX,
    };
    let account_id = None;
    let period = ChartPeriod::ThisMonth;
    [
        ReadyChart::MoneyInAndOut {
            months: SIX,
            account_id,
        },
        ReadyChart::AccountBalanceByMonth {
            months: SIX,
            account_id,
        },
        ReadyChart::OpenByDueMonth,
        ReadyChart::ExpensesByCategory { period },
        ReadyChart::MoneyLeftByMonth {
            months: SIX,
            account_id,
        },
        ReadyChart::ExpectedCash,
        ReadyChart::BalanceByAccount,
        ReadyChart::OverdueByDelay,
        ReadyChart::IncomeByCategory { period },
        ReadyChart::ExpensesByMonth { months: SIX },
        ReadyChart::CategoryByMonth {
            months: SIX,
            category_id,
        },
        ReadyChart::PaidBySupplier { period },
        ReadyChart::ReceivableByClient,
        ReadyChart::PayableBySupplier,
        ReadyChart::PayableByCategory,
        ReadyChart::GrainTradesByMonth(grain),
        ReadyChart::OwnStockByMonth(grain),
        ReadyChart::StockByProduct,
        ReadyChart::GrainTradeValuesByMonth(grain),
        ReadyChart::GrainAveragePricesByMonth(grain),
        ReadyChart::BoardPriceByMonth {
            months: SIX,
            product_id,
        },
        ReadyChart::ThirdPartyStockByMonth(grain),
        ReadyChart::StockByHarvest { product_id },
        ReadyChart::StockAtBoardPrice,
        ReadyChart::FarmSalesByMonth(grain),
        ReadyChart::PurchasesByProducer { product_id, period },
        ReadyChart::SalesByBuyer { product_id, period },
        ReadyChart::ScaleMovementByMonth {
            months: SIX,
            product_id,
        },
        ReadyChart::GrainLossesByMonth(grain),
        ReadyChart::InputPurchasesByMonth { months: SIX },
        ReadyChart::HarvestedByMonth {
            crop: Crop::parse("soybean").unwrap(),
            harvest: None,
            months: SIX,
        },
        ReadyChart::FieldCostPerHectare { harvest },
        ReadyChart::WithdrawalsByMonth(grain),
        ReadyChart::FieldYieldPerHectare { harvest },
    ]
}

#[tokio::test]
async fn money_by_month_fills_the_empty_months_and_marks_the_current_one() {
    let world = World::new();
    world
        .sources
        .change(|figures| figures.account_months = Some(first_table()));

    let money = of_owner(
        &world,
        ReadyChart::MoneyInAndOut {
            months: SIX,
            account_id: None,
        },
    )
    .await;
    let left = of_owner(
        &world,
        ReadyChart::MoneyLeftByMonth {
            months: SIX,
            account_id: Some(world.account),
        },
    )
    .await;

    assert_eq!(
        points(&money, SeriesKey::MoneyIn),
        [
            "50000.00",
            "0.00",
            "0.00",
            "5000.00",
            "120000.00",
            "10000.00"
        ]
    );
    assert_eq!(
        points(&money, SeriesKey::MoneyOut),
        [
            "20000.00",
            "30000.00",
            "0.00",
            "120000.00",
            "45000.00",
            "0.00"
        ]
    );
    assert_eq!(money.notes, [Note::TransfersLeftOut]);
    let shown = months(&money);
    assert_eq!(shown[0], ("2026-06".to_string(), false));
    assert_eq!(shown[4], ("2026-10".to_string(), false));
    assert_eq!(shown[5], ("2026-11".to_string(), true));
    assert_eq!(
        points(&left, SeriesKey::Left),
        [
            "30000.00",
            "-30000.00",
            "0.00",
            "-115000.00",
            "75000.00",
            "10000.00"
        ]
    );
    assert_eq!(left.notes, [Note::NotProfit, Note::OneAccount]);
    world.sources.read(|figures| {
        assert_eq!(
            figures.windows[0],
            MonthWindow {
                from: day("2026-06-01"),
                until: day("2026-12-01"),
            }
        );
    });
}

#[tokio::test]
async fn a_month_without_an_account_is_missing_and_a_zero_balance_is_a_value() {
    let world = World::new();
    let chart = ReadyChart::AccountBalanceByMonth {
        months: SIX,
        account_id: None,
    };
    world
        .sources
        .change(|figures| figures.account_months = Some(first_table()));
    let balance = of_owner(&world, chart).await;
    assert_eq!(
        points(&balance, SeriesKey::Balance),
        [
            "no_account",
            "100000.00",
            "no_account",
            "-15000.00",
            "60000.00",
            "70000.00"
        ]
    );
    assert!(balance.notes.is_empty() && !balance.empty);

    let mut opened = AccountMonths::default();
    opened.months.push(AccountMonth {
        month: day("2026-11-01"),
        balance: Some(0),
        ..AccountMonth::default()
    });
    for (months, empty, notes) in [
        (opened, false, vec![]),
        (AccountMonths::default(), true, vec![]),
        (
            AccountMonths {
                dated_ahead: true,
                ..AccountMonths::default()
            },
            false,
            vec![Note::MoneyDatedAhead],
        ),
    ] {
        world
            .sources
            .change(|figures| figures.account_months = Some(months));
        let balance = of_owner(&world, chart).await;
        assert_eq!((balance.empty, balance.notes), (empty, notes));
    }
}

#[tokio::test]
async fn the_window_turns_with_the_month_in_brasilia() {
    let world = World::new();
    world
        .sources
        .change(|figures| figures.account_months = Some(AccountMonths::default()));
    let chart = ReadyChart::MoneyInAndOut {
        months: Months::Twelve,
        account_id: None,
    };
    for (at, first, last) in [
        ("2026-12-01T02:59:59Z", "2025-12", "2026-11"),
        ("2026-12-01T03:00:00Z", "2026-01", "2026-12"),
    ] {
        let chart = evaluated_at(&world, &world.owner(), chart, at.parse().unwrap())
            .await
            .unwrap();
        let shown = months(&chart);
        assert_eq!(shown.len(), 12);
        assert_eq!(shown[0].0, first);
        assert_eq!(shown[11], (last.to_string(), true));
        assert!(chart.empty);
    }
}

#[tokio::test]
async fn the_open_installments_fall_on_their_columns() {
    let world = World::new();
    world
        .sources
        .change(|figures| figures.open_by_due = open_of_ac_32());

    let due = of_owner(&world, ReadyChart::OpenByDueMonth).await;
    let late = of_owner(&world, ReadyChart::OverdueByDelay).await;

    assert_eq!(
        points(&due, SeriesKey::ToReceive),
        [
            "8000.00", "12000.00", "30000.00", "0.00", "10000.00", "0.00", "0.00", "0.00"
        ]
    );
    assert_eq!(
        points(&due, SeriesKey::ToPay),
        [
            "5000.00", "3000.00", "20000.00", "15000.00", "0.00", "0.00", "0.00", "40000.00"
        ]
    );
    assert_eq!(columns(&due)[0], Column::Overdue);
    assert_eq!(columns(&due)[7], Column::Later);
    assert_eq!(months(&due)[0], ("2026-11".to_string(), false));
    assert_eq!(months(&due)[5], ("2027-04".to_string(), false));
    assert_eq!(
        points(&late, SeriesKey::ToReceive),
        ["5000.00", "0.00", "3000.00", "0.00"]
    );
    assert_eq!(
        points(&late, SeriesKey::ToPay),
        ["0.00", "0.00", "0.00", "5000.00"]
    );
    assert_eq!(
        columns(&late),
        [Delay::To30, Delay::To60, Delay::To90, Delay::Over90].map(Column::Late)
    );
}

#[tokio::test]
async fn the_expected_cash_adds_up_to_the_projected_one() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.accounts.insert(world.account, 7_000_000);
        figures.open_by_due = open_of_ac_32();
    });

    let cash = of_owner(&world, ReadyChart::ExpectedCash).await;

    assert_eq!(
        points(&cash, SeriesKey::Expected),
        [
            "82000.00", "92000.00", "77000.00", "87000.00", "87000.00", "87000.00", "47000.00"
        ]
    );
    assert_eq!(cash.notes, [Note::ExpectedCash]);
    assert!(months(&cash).iter().all(|(_, in_progress)| !in_progress));
    assert_eq!(world.sources.calls(), ["account_balance", "open_by_due"]);
}

#[tokio::test]
async fn more_than_8_categories_leave_7_bars_and_the_rest() {
    let world = World::new();
    let october = |name: &str, amount| category(name, &[("2026-10-01", false, amount)]);
    let mut categories: Vec<CategoryMonths> = [
        ("Diversos", 50_000),
        ("Combustível", 1_800_000),
        ("Frete", 1_200_000),
        ("Energia", 900_000),
        ("Manutenção", 750_000),
        ("Peças", 500_000),
        ("Escritório", 300_000),
        ("Seguros", 250_000),
        ("Limpeza", 90_000),
        ("Telefone", 60_000),
    ]
    .map(|(name, amount)| october(name, amount))
    .into();
    let mut grain = october("Compra de grão", 25_000_000);
    grain.outside = true;
    categories.push(grain);
    expenses(&world, categories.clone());
    let chart = ReadyChart::ExpensesByCategory {
        period: ChartPeriod::LastMonth,
    };

    let many = of_owner(&world, chart).await;

    let shown = bars(&many);
    assert_eq!(
        shown.bars.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        [
            "Combustível",
            "Frete",
            "Energia",
            "Manutenção",
            "Peças",
            "Escritório",
            "Seguros"
        ]
    );
    assert_eq!(shown.rest, Some((3, "2000.00")));
    assert_eq!(shown.total, ("59000.00", false));
    assert_eq!(
        shown.period,
        Some(Dates {
            from: day("2026-10-01"),
            to: day("2026-10-31"),
        })
    );

    expenses(&world, categories[..8].to_vec());
    let eight = of_owner(&world, chart).await;
    assert_eq!(bars(&eight).bars.len(), 8);
    assert_eq!(bars(&eight).rest, None);
}

#[tokio::test]
async fn last_year_changes_at_midnight_of_1_january_in_brasilia() {
    let world = World::new();
    expenses(
        &world,
        vec![category("Frete", &[("2026-12-01", false, 1_200_000)])],
    );
    let chart = ReadyChart::ExpensesByCategory {
        period: ChartPeriod::LastYear,
    };

    for (at, from, to) in [
        ("2027-01-01T02:59:59Z", "2025-01-01", "2025-12-31"),
        ("2027-01-01T03:00:00Z", "2026-01-01", "2026-12-31"),
    ] {
        let drawn = evaluated_at(&world, &world.owner(), chart, at.parse().unwrap())
            .await
            .unwrap();

        let (from, to) = (day(from), day(to));
        assert_eq!(bars(&drawn).period, Some(Dates { from, to }), "{at}");
        let asked = world
            .sources
            .read(|figures| figures.windows.last().copied())
            .unwrap();
        assert_eq!((asked.from, asked.last_day()), (from, to), "{at}");
    }
}

#[tokio::test]
async fn bars_are_ranked_by_size_without_the_sign_and_ties_by_name() {
    let world = World::new();
    let account = |name: &str, balance| AccountBalance {
        id: Uuid::now_v7(),
        name: name.to_string(),
        balance,
    };
    world.sources.change(|figures| {
        figures.account_balances = vec![
            account("Caixa", 30_000),
            account("Banco", 30_000),
            account("Cartão", -50_000),
            account("Cofre", 0),
        ];
    });

    let balances = of_owner(&world, ReadyChart::BalanceByAccount).await;

    let shown = bars(&balances);
    assert_eq!(
        shown.bars,
        [
            ("Cartão", "-500.00"),
            ("Banco", "300.00"),
            ("Caixa", "300.00"),
            ("Cofre", "0.00")
        ]
    );
    assert_eq!(shown.total, ("100.00", false));
    assert_eq!(shown.period, None);

    world
        .sources
        .change(|figures| figures.account_balances = vec![account("Caixa", 0)]);
    assert!(!of_owner(&world, ReadyChart::BalanceByAccount).await.empty);
    world
        .sources
        .change(|figures| figures.account_balances.clear());
    assert!(of_owner(&world, ReadyChart::BalanceByAccount).await.empty);
}

#[tokio::test]
async fn payroll_is_one_bar_with_the_permission_and_nothing_without_it() {
    let world = World::new();
    let november = "2026-11-01";
    let mut between_companies = category("Rateio entre empresas", &[(november, true, 70_000)]);
    between_companies.outside = true;
    let mut grain = category("Compra de grãos", &[(november, false, 900_000)]);
    grain.outside = true;
    expenses(
        &world,
        vec![
            grain,
            category(
                "Frete",
                &[(november, false, 100_000), (november, true, 5_000)],
            ),
            CategoryMonths {
                is_payroll: true,
                ..category("Salário da Ana", &[(november, true, 200_000)])
            },
            between_companies,
        ],
    );
    let by_category = ReadyChart::ExpensesByCategory {
        period: ChartPeriod::ThisMonth,
    };
    let by_month = ReadyChart::ExpensesByMonth { months: SIX };

    for permission in ["payroll_summary:read", "payroll:read"] {
        let member = world.member(&["finance_report:read", permission]);
        let chart = evaluated(&world, &member, by_category).await.unwrap();
        let shown = bars(&chart);
        assert_eq!(shown.bars, [("Pessoal", "2750.00"), ("Frete", "1000.00")]);
        assert_eq!(shown.total, ("3750.00", false));
        let total = shown.total.0.to_string();
        assert_eq!(
            chart.notes,
            [Note::GrainAndWithheldLeftOut, Note::OffsetsIncluded]
        );
        assert!(!format!("{chart:?}").contains("Rateio"));
        assert!(!format!("{chart:?}").contains("Compra"));
        assert!(!format!("{chart:?}").contains("Ana"));
        let chart = evaluated(&world, &member, by_month).await.unwrap();
        assert_eq!(points(&chart, SeriesKey::Expenses)[5], total);
    }

    let member = world.member(&["finance_report:read"]);
    let hidden = [
        Note::PayrollHidden,
        Note::GrainAndWithheldLeftOut,
        Note::OffsetsIncluded,
    ];
    let chart = evaluated(&world, &member, by_category).await.unwrap();
    assert_eq!(bars(&chart).bars, [("Frete", "1000.00")]);
    assert_eq!(bars(&chart).total, ("1000.00", true));
    let total = bars(&chart).total.0.to_string();
    assert_eq!(chart.notes, hidden);
    let chart = evaluated(&world, &member, by_month).await.unwrap();
    assert_eq!(points(&chart, SeriesKey::Expenses)[5], total);
    assert_eq!(chart.notes, hidden);

    expenses(&world, Vec::new());
    let chart = evaluated(&world, &member, by_category).await.unwrap();
    assert_eq!((chart.empty, chart.notes), (true, hidden.to_vec()));
}

#[tokio::test]
async fn the_income_has_its_own_bars_its_total_and_its_note() {
    let world = World::new();
    let november = "2026-11-01";
    world.sources.change(|figures| {
        figures.categories = vec![
            (
                CategoryKind::Income,
                category("Armazenagem", &[(november, false, 120_000)]),
            ),
            (
                CategoryKind::Expense,
                category("Frete", &[(november, false, 990_000)]),
            ),
            (
                CategoryKind::Income,
                category("Venda de soja", &[(november, false, 450_000)]),
            ),
        ];
    });
    let chart = of_owner(
        &world,
        ReadyChart::IncomeByCategory {
            period: ChartPeriod::ThisMonth,
        },
    )
    .await;

    assert_eq!(
        bars(&chart).bars,
        [("Venda de soja", "4500.00"), ("Armazenagem", "1200.00")]
    );
    assert_eq!(bars(&chart).total, ("5700.00", false));
    assert_eq!(chart.notes, [Note::OffsetsIncluded]);
}

#[tokio::test]
async fn one_category_shows_payroll_only_when_it_is_a_payroll_one() {
    let world = World::new();
    let november = "2026-11-01";
    let freight = category(
        "Frete",
        &[(november, false, 100_000), (november, true, 5_000)],
    );
    let wages = CategoryMonths {
        is_payroll: true,
        ..category("Salários", &[(november, true, 200_000)])
    };
    let (freight_id, wages_id) = (freight.id, wages.id);
    expenses(&world, vec![freight, wages]);
    let of = |category_id| ReadyChart::CategoryByMonth {
        months: SIX,
        category_id,
    };

    let chart = of_owner(&world, of(freight_id)).await;
    assert_eq!(points(&chart, SeriesKey::Category)[5], "1000.00");
    assert_eq!(chart.notes, [Note::PayrollLeftOut, Note::OffsetsIncluded]);
    let chart = of_owner(&world, of(wages_id)).await;
    assert_eq!(points(&chart, SeriesKey::Category)[5], "2000.00");
    assert_eq!(chart.notes, [Note::OffsetsIncluded]);

    let member = world.member(&["finance_report:read", "category:read"]);
    assert!(evaluated(&world, &member, of(freight_id)).await.is_ok());
    assert_eq!(
        evaluated(&world, &member, of(wages_id)).await,
        Err(CardState::NoPermission)
    );
    assert_eq!(
        evaluated(&world, &member, of(Uuid::now_v7())).await,
        Err(CardState::Unavailable(Unavailable::NotFound))
    );
}

#[tokio::test]
async fn each_chart_needs_all_its_permissions_and_reads_nothing_without_one() {
    let world = World::new();
    world
        .sources
        .change(|figures| figures.account_months = Some(first_table()));
    let freight = category("Frete", &[]);
    let charts = all_charts(freight.id, world.soy, world.soy_harvest);
    expenses(&world, vec![freight]);
    let needed: [&[&str]; 34] = [
        &["transaction:read"],
        &["account:read", "transaction:read"],
        &["title:read"],
        &["finance_report:read"],
        &["transaction:read"],
        &["account:read", "title:read"],
        &["account:read"],
        &["title:read"],
        &["finance_report:read"],
        &["finance_report:read"],
        &["finance_report:read", "category:read"],
        &["finance_report:read", "title:read"],
        &["title:read"],
        &["title:read"],
        &["title:read", "category:read"],
        &["finance_report:read"],
        &["stock_balance:read"],
        &["stock_balance:read"],
        &["finance_report:read"],
        &["finance_report:read"],
        &["board_price:read"],
        &["stock_balance:read"],
        &["stock_balance:read"],
        &["stock_balance:read", "board_price:read"],
        &["finance_report:read"],
        &["finance_report:read", "purchase:read"],
        &["finance_report:read", "sale:read"],
        &["ticket:read"],
        &["movement:read"],
        &["input_purchase:read"],
        &["field_harvest:read"],
        &["field_cost:read"],
        &["withdrawal:read"],
        &["field_cost:read"],
    ];
    let mut every: Vec<&str> = needed.concat();
    every.extend(["payroll:read", "payroll_summary:read"]);

    for ((chart, id), needed) in charts.into_iter().zip(ChartId::ALL).zip(needed) {
        assert_eq!(chart.id(), *id);
        let member = world.member(needed);
        assert!(evaluated(&world, &member, chart).await.is_ok(), "{id:?}");
        let read = world.sources.calls().len();
        for missing in needed {
            let others: Vec<&str> = every
                .iter()
                .copied()
                .filter(|permission| permission != missing)
                .collect();
            assert_eq!(
                evaluated(&world, &world.member(&others), chart).await,
                Err(CardState::NoPermission),
                "{id:?} without {missing}"
            );
        }
        assert_eq!(world.sources.calls().len(), read, "{id:?}");
    }
}

#[tokio::test]
async fn an_unknown_account_is_unavailable_and_a_source_that_fails_hides_the_chart() {
    let world = World::new();
    world
        .sources
        .change(|figures| figures.account_months = Some(first_table()));
    let unknown = ReadyChart::MoneyInAndOut {
        months: SIX,
        account_id: Some(Uuid::now_v7()),
    };
    assert_eq!(
        evaluated(&world, &world.owner(), unknown).await,
        Err(CardState::Unavailable(Unavailable::NotFound))
    );

    world.sources.change(|figures| {
        figures.failing.extend([
            "account_months",
            "account_balances",
            "open_by_due",
            "categories_by_month",
            "category_by_month",
            "paid_by_partner",
            "open_by_partner",
            "payable_by_category",
            "trades_by_month",
            "board_prices_by_month",
            "own_stock_by_month",
            "third_party_stock_by_month",
            "grain_stock",
            "bought_by_producer",
            "sold_by_buyer",
            "weighed_by_month",
            "losses_by_month",
            "input_purchases_by_month",
            "harvested_by_month",
            "planting_costs",
            "withdrawn_by_month",
            "planting_yields",
        ]);
    });
    for chart in all_charts(Uuid::now_v7(), world.soy, world.soy_harvest) {
        assert_eq!(
            evaluated(&world, &world.owner(), chart).await,
            Err(CardState::Failed(Failure::Source)),
            "{chart:?}"
        );
    }
}

#[tokio::test]
async fn a_value_too_large_is_only_its_own_point() {
    let world = World::new();
    let huge = 10_i128.pow(37);
    world.sources.change(|figures| {
        let mut table = first_table();
        table.months[0].money_in = huge;
        table.months[1].money_out = i128::MIN;
        figures.account_months = Some(table);
    });
    let left = of_owner(
        &world,
        ReadyChart::MoneyLeftByMonth {
            months: SIX,
            account_id: None,
        },
    )
    .await;

    let shown = points(&left, SeriesKey::Left);
    assert_eq!(&shown[..3], ["too_large", "too_large", "0.00"]);
    assert_eq!(shown[5], "10000.00");
    assert!(!left.empty);
}

fn with(world: &World, side: OpenSide, name: Option<&str>, amount: i128) -> Uuid {
    let id = Uuid::now_v7();
    world.sources.change(|figures| {
        let partner_id = Some(id);
        figures.open_by_partner.push((
            side,
            PartnerAmount {
                partner_id,
                amount,
                encontro: 0,
            },
        ));
        if let Some(name) = name {
            figures.partner_names.insert(id, name.to_string());
        }
    });
    id
}

fn names(chart: &Chart) -> Vec<BarName> {
    match &chart.drawing {
        Drawing::Bars { bars, .. } => bars.iter().map(|bar| bar.name.clone()).collect(),
        Drawing::Columns { .. } => unreachable!("bars"),
    }
}

#[tokio::test]
async fn people_are_ranked_and_only_the_ones_drawn_and_their_ties_are_named() {
    let world = World::new();
    let side = OpenSide::ToReceive;
    for index in 0..6_i128 {
        with(&world, side, Some("Igual"), 90_000 - index);
    }
    let tied = [
        with(&world, side, Some("Zilda"), 50_000),
        with(&world, side, Some("Ana"), 50_000),
    ];
    let small = with(&world, side, Some("Pequena"), 1);
    with(&world, OpenSide::ToPay, Some("Outro lado"), 7);

    let chart = of_owner(&world, ReadyChart::ReceivableByClient).await;

    let shown = bars(&chart);
    assert_eq!(shown.bars.len(), 7);
    assert_eq!(shown.bars[5], ("Igual", "899.95"));
    assert_eq!(shown.bars[6], ("Ana", "500.00"));
    assert_eq!(shown.rest, Some((2, "500.01")));
    assert_eq!(shown.total, ("6399.86", false));
    assert_eq!((shown.period, chart.notes), (None, Vec::new()));
    let asked = world.sources.read(|figures| figures.names_asked.clone());
    assert_eq!(asked.len(), 8);
    assert!(tied.iter().all(|id| asked.contains(id)) && !asked.contains(&small));
    assert_eq!(world.sources.calls(), ["open_by_partner", "partner_names"]);
}

#[tokio::test]
async fn who_was_removed_and_what_has_no_supplier_keep_their_bars_without_a_name() {
    let world = World::new();
    with(&world, OpenSide::ToPay, None, 30_000);
    with(&world, OpenSide::ToPay, Some("Loja"), 20_000);
    world.sources.change(|figures| {
        let none = PartnerAmount {
            partner_id: None,
            amount: 10_000,
            encontro: 0,
        };
        figures.open_by_partner.push((OpenSide::ToPay, none));
        figures.paid_by_partner = vec![none];
    });

    let chart = of_owner(&world, ReadyChart::PayableBySupplier).await;
    assert_eq!(
        names(&chart),
        [
            BarName::RemovedPartner,
            BarName::Text("Loja".to_string()),
            BarName::NoPartner
        ]
    );
    assert_eq!(bars(&chart).total, ("600.00", true));
    assert_eq!(chart.notes, [Note::PayrollLeftOut]);

    let calls = world.sources.calls().len();
    let period = ChartPeriod::LastMonth;
    let paid = of_owner(&world, ReadyChart::PaidBySupplier { period }).await;
    assert_eq!(names(&paid), [BarName::NoPartner]);
    assert_eq!(world.sources.calls().len(), calls + 1);
    assert_eq!(bars(&paid).total, ("100.00", true));
    assert_eq!(
        bars(&paid).period,
        Some(Dates {
            from: day("2026-10-01"),
            to: day("2026-10-31"),
        })
    );
    assert_eq!(
        paid.notes,
        [
            Note::PayrollLeftOut,
            Note::GrainAndWithheldLeftOut,
            Note::OffsetsIncluded
        ]
    );
}

#[tokio::test]
async fn names_that_cannot_be_read_hide_the_chart_of_people() {
    let world = World::new();
    with(&world, OpenSide::ToReceive, Some("Ana"), 10);
    world.sources.change(|figures| {
        figures.failing.insert("partner_names");
    });

    assert_eq!(
        evaluated(&world, &world.owner(), ReadyChart::ReceivableByClient).await,
        Err(CardState::Failed(Failure::Source))
    );
}

#[tokio::test]
async fn the_open_bills_have_a_bar_per_category() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.payable_by_category = [("Frete", 5_000), ("Energia", 9_000)]
            .map(|(name, amount)| CategoryOpen {
                id: Uuid::now_v7(),
                name: name.to_string(),
                amount,
            })
            .into();
    });

    let chart = of_owner(&world, ReadyChart::PayableByCategory).await;

    assert_eq!(
        bars(&chart).bars,
        [("Energia", "90.00"), ("Frete", "50.00")]
    );
    assert_eq!(bars(&chart).total, ("140.00", true));
    assert_eq!(chart.notes, [Note::PayrollLeftOut]);
}

#[tokio::test]
async fn a_company_with_a_credit_card_reads_that_the_bills_are_left_out() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.cards_with_bills.insert(Uuid::now_v7());
    });

    for chart in [ReadyChart::PayableBySupplier, ReadyChart::PayableByCategory] {
        assert_eq!(
            of_owner(&world, chart).await.notes,
            [Note::PayrollLeftOut, Note::CardBillsLeftOut]
        );
    }
}

const fn soy_months(product_id: Uuid, harvest: Option<Uuid>) -> GrainMonths {
    GrainMonths {
        product_id,
        harvest,
        months: SIX,
    }
}

fn grams(sacks: i128) -> i128 {
    sacks.checked_mul(GRAMS_PER_SACK).unwrap()
}

fn priced(sacks: i128, priced_sacks: i128, cents: i128) -> Traded {
    Traded {
        quantity: grams(sacks),
        priced_quantity: grams(priced_sacks),
        priced_value: cents,
    }
}

fn trades_of_ac_49(world: &World) {
    world.sources.change(|figures| {
        figures.trades = [
            (
                "2026-09-01",
                priced(3_500, 3_500, 38_500_000),
                priced(1_400, 1_400, 16_800_000),
            ),
            (
                "2026-10-01",
                priced(2_000, 2_000, 23_000_000),
                priced(2_500, 2_000, 24_400_000),
            ),
            (
                "2026-11-01",
                Traded::default(),
                priced(1_000, 1_000, 12_300_000),
            ),
        ]
        .into_iter()
        .map(|(month, bought, sold)| TradesOfMonth {
            month: day(month),
            trades: Position { bought, sold },
        })
        .collect();
    });
}

fn grain_bar(product_id: Uuid, product: &str, harvest: Option<&str>, sacks: i128) -> GrainStock {
    GrainStock {
        product_id,
        product: product.to_string(),
        harvest: harvest.map(|name| (Uuid::now_v7(), name.to_string())),
        quantity: grams(sacks),
    }
}

#[tokio::test]
async fn the_trades_are_shown_in_sacks_in_reais_and_by_sack() {
    let world = World::new();
    trades_of_ac_49(&world);
    let grain = soy_months(world.soy, Some(world.soy_harvest));

    let sacks = of_owner(&world, ReadyChart::GrainTradesByMonth(grain)).await;
    let values = of_owner(&world, ReadyChart::GrainTradeValuesByMonth(grain)).await;
    let prices = of_owner(&world, ReadyChart::GrainAveragePricesByMonth(grain)).await;
    let farm = of_owner(&world, ReadyChart::FarmSalesByMonth(grain)).await;

    assert_eq!(
        (sacks.unit, values.unit, prices.unit, farm.unit),
        (Unit::Sack, Unit::Brl, Unit::BrlPerSack, Unit::Sack)
    );
    assert_eq!(
        points(&sacks, SeriesKey::Bought),
        ["0.00", "0.00", "0.00", "3500.00", "2000.00", "0.00"]
    );
    let sold = ["0.00", "0.00", "0.00", "1400.00", "2500.00", "1000.00"];
    assert_eq!(points(&sacks, SeriesKey::Sold), sold);
    assert_eq!(points(&farm, SeriesKey::Sold), sold);
    assert_eq!(points(&values, SeriesKey::Sold)[4], "244000.00");
    assert_eq!(
        points(&prices, SeriesKey::Bought),
        [
            "no_priced_purchase",
            "no_priced_purchase",
            "no_priced_purchase",
            "110.00",
            "115.00",
            "no_priced_purchase"
        ]
    );
    assert_eq!(
        points(&prices, SeriesKey::Sold),
        [
            "no_priced_sale",
            "no_priced_sale",
            "no_priced_sale",
            "120.00",
            "122.00",
            "123.00"
        ]
    );
    assert_eq!(sacks.notes, []);
    assert_eq!(values.notes, [Note::OnlyPriced]);
    assert_eq!(prices.notes, [Note::OnlyPriced]);
    assert_eq!(farm.notes, [Note::FarmOwnStock]);
    assert_eq!(
        sacks.chosen,
        Chosen {
            product: Some(BarName::Text("Soja".to_string())),
            harvest: Some(BarName::Text("Soja atual".to_string())),
        }
    );
    assert_eq!(
        world.sources.read(|figures| figures.grain_asked.clone()),
        [(world.soy, Some(world.soy_harvest)); 4]
    );
}

#[tokio::test]
async fn a_product_without_a_trade_or_a_price_is_empty() {
    let world = World::new();
    let grain = soy_months(world.soy, None);

    for chart in [
        ReadyChart::GrainTradesByMonth(grain),
        ReadyChart::GrainAveragePricesByMonth(grain),
        ReadyChart::OwnStockByMonth(grain),
        ReadyChart::BoardPriceByMonth {
            months: SIX,
            product_id: world.soy,
        },
        ReadyChart::StockByProduct,
        ReadyChart::StockAtBoardPrice,
    ] {
        assert!(of_owner(&world, chart).await.empty, "{chart:?}");
    }
}

#[tokio::test]
async fn a_month_traded_without_a_price_is_zero_in_reais_and_missing_in_the_average() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.trades = vec![TradesOfMonth {
            month: day("2026-10-01"),
            trades: Position {
                bought: priced(500, 0, 0),
                sold: priced(300, 0, 0),
            },
        }];
    });
    let grain = soy_months(world.soy, None);

    let sacks = of_owner(&world, ReadyChart::GrainTradesByMonth(grain)).await;
    let values = of_owner(&world, ReadyChart::GrainTradeValuesByMonth(grain)).await;
    let prices = of_owner(&world, ReadyChart::GrainAveragePricesByMonth(grain)).await;

    assert_eq!(points(&sacks, SeriesKey::Bought)[4], "500.00");
    assert_eq!(points(&values, SeriesKey::Bought)[4], "0.00");
    assert_eq!(points(&values, SeriesKey::Sold)[4], "0.00");
    assert_eq!(values.notes, [Note::OnlyPriced]);
    assert_eq!(points(&prices, SeriesKey::Bought)[4], "no_priced_purchase");
    assert_eq!(points(&prices, SeriesKey::Sold)[4], "no_priced_sale");
}

#[tokio::test]
async fn the_stock_at_the_lousa_without_any_price_is_empty_and_still_lists_the_products() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.grain_stock = vec![grain_bar(world.soy, "Soja", None, 1_000)];
        figures.board_prices = HashMap::new();
    });

    let chart = of_owner(&world, ReadyChart::StockAtBoardPrice).await;

    assert!(chart.empty);
    assert!(bars(&chart).bars.is_empty());
    let Drawing::Bars { without_price, .. } = &chart.drawing else {
        unreachable!("bars");
    };
    assert_eq!(*without_price, [BarName::Text("Soja".to_string())]);
}

#[tokio::test]
async fn the_months_of_stock_and_of_the_lousa_end_in_brasilia() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.stock_months = vec![0, 0, 0, 0, 1_280 * GRAMS_PER_SACK, 1_280 * GRAMS_PER_SACK];
        figures.board_months = vec![None, None, None, Some(11_200), Some(11_500), Some(11_800)];
    });
    let grain = soy_months(world.soy, None);

    let own = of_owner(&world, ReadyChart::OwnStockByMonth(grain)).await;
    let ends = world.sources.read(|figures| figures.ends.clone());
    let lousa = of_owner(
        &world,
        ReadyChart::BoardPriceByMonth {
            months: SIX,
            product_id: world.soy,
        },
    )
    .await;
    let calls = world.sources.calls().len();
    let third = of_owner(&world, ReadyChart::ThirdPartyStockByMonth(grain)).await;

    assert_eq!(ends.len(), 6);
    assert_eq!(ends[4].to_rfc3339(), "2026-11-01T03:00:00+00:00");
    assert_eq!(points(&own, SeriesKey::Stock)[4..], ["1280.00", "1280.00"]);
    assert_eq!(own.notes, [Note::CompanyStock]);
    assert_eq!(months(&own)[5], ("2026-11".to_string(), true));
    assert_eq!(
        points(&lousa, SeriesKey::Price)[2..],
        ["no_board_price", "112.00", "115.00", "118.00"]
    );
    assert_eq!(lousa.unit, Unit::BrlPerSack);
    assert_eq!(third.notes, [Note::TodaysShareholders]);
    assert_eq!(
        world
            .sources
            .read(|figures| figures.owners_left_out.clone()),
        [world.shareholder]
    );
    assert_eq!(world.sources.calls().len() - calls, 3);
}

#[tokio::test]
async fn products_are_ranked_and_never_added_up() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.grain_stock = (1..=10)
            .map(|sacks| grain_bar(Uuid::now_v7(), &format!("Grão {sacks:02}"), None, sacks))
            .collect();
        let split = Uuid::now_v7();
        figures.grain_stock.extend([
            grain_bar(split, "Zerado", None, 90),
            grain_bar(split, "Zerado", Some("Safra"), -90),
        ]);
    });

    let chart = of_owner(&world, ReadyChart::StockByProduct).await;

    let Drawing::Bars {
        bars,
        rest,
        total,
        left_out,
        ..
    } = &chart.drawing
    else {
        unreachable!("bars");
    };
    assert_eq!(chart.unit, Unit::Sack);
    assert_eq!(bars.len(), 8);
    assert_eq!(bars[0].name, BarName::Text("Grão 10".to_string()));
    assert_eq!(bars[7].value, "3.00");
    assert_eq!((rest, total, *left_out), (&None, &None, 2));
}

#[tokio::test]
async fn the_stock_of_one_product_adds_up_by_harvest_with_none() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.grain_stock = vec![
            grain_bar(world.soy, "Soja", Some("Soja atual"), 700),
            grain_bar(world.soy, "Soja", None, -20),
            grain_bar(world.corn, "Milho", None, 5_000),
        ];
    });
    let chart = ReadyChart::StockByHarvest {
        product_id: world.soy,
    };

    let owner = of_owner(&world, chart).await;
    let member = world.member(&["stock_balance:read"]);
    let hidden = evaluated(&world, &member, chart).await.unwrap();

    assert_eq!(
        bars(&owner).bars,
        [("Soja atual", "700.00"), ("Sem safra", "-20.00")]
    );
    assert_eq!(bars(&owner).total, ("680.00", false));
    assert_eq!(names(&hidden), [BarName::Hidden, BarName::NoHarvest]);
    assert_eq!(hidden.chosen.product, Some(BarName::Hidden));
    assert_eq!(bars(&hidden).total, ("680.00", false));
}

#[tokio::test]
async fn the_stock_at_the_lousa_tells_the_products_without_a_price() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.grain_stock = vec![
            grain_bar(world.soy, "Soja", Some("Soja atual"), 1_000),
            grain_bar(world.soy, "Soja", None, 100),
            grain_bar(world.corn, "Milho", None, 5_000),
        ];
        figures.board_prices = HashMap::from([(world.soy, 11_800)]);
    });
    let without_price = |chart: &Chart| match &chart.drawing {
        Drawing::Bars { without_price, .. } => without_price.clone(),
        Drawing::Columns { .. } => unreachable!("bars"),
    };

    let owner = of_owner(&world, ReadyChart::StockAtBoardPrice).await;
    let member = world.member(&["stock_balance:read", "board_price:read"]);
    let hidden = evaluated(&world, &member, ReadyChart::StockAtBoardPrice)
        .await
        .unwrap();

    assert_eq!(owner.unit, Unit::Brl);
    assert_eq!(bars(&owner).bars, [("Soja", "129800.00")]);
    assert_eq!(bars(&owner).total, ("129800.00", false));
    assert_eq!(without_price(&owner), [BarName::Text("Milho".to_string())]);
    assert_eq!(names(&hidden), [BarName::Hidden]);
    assert_eq!(without_price(&hidden), [BarName::Hidden]);
}

#[tokio::test]
async fn a_product_that_is_no_grain_and_a_harvest_of_another_crop_are_unavailable() {
    let world = World::new();
    for (product_id, harvest) in [
        (world.diesel, None),
        (world.neighbour.grain, None),
        (Uuid::now_v7(), None),
        (world.soy, Some(world.corn_first)),
        (world.soy, Some(world.neighbour.harvest)),
        (world.soy, Some(Uuid::now_v7())),
    ] {
        let chart = ReadyChart::OwnStockByMonth(soy_months(product_id, harvest));
        assert_eq!(
            evaluated(&world, &world.owner(), chart).await,
            Err(CardState::Unavailable(Unavailable::NotFound))
        );
    }
    assert!(!world.sources.calls().contains(&"own_stock_by_month"));
}

#[test]
fn a_chart_of_another_kind_of_company_is_not_served_after_the_permission() {
    let world = World::new();
    let refused = |permissions: &[&str]| {
        refusal(
            ChartId::BoardPriceByMonth,
            &world.member(permissions),
            CompanyKind::Farm,
        )
    };

    assert_eq!(refused(&[]), Some(CardState::NoPermission));
    assert_eq!(
        refused(&["board_price:read"]),
        Some(CardState::Unavailable(Unavailable::NotServed))
    );
}

#[tokio::test]
async fn who_sold_and_who_bought_the_grain_are_ranked_in_sacks() {
    let world = World::new();
    let (known, removed) = (Uuid::now_v7(), Uuid::now_v7());
    let partner = |partner_id, sacks| PartnerAmount {
        partner_id,
        amount: grams(sacks),
        encontro: 0,
    };
    world.sources.change(|figures| {
        figures.partner_names = HashMap::from([(known, "João".to_string())]);
        figures.bought_by_producer = vec![partner(Some(removed), 40), partner(Some(known), 100)];
        figures.sold_by_buyer = (1..=9)
            .map(|sacks| partner(Some(Uuid::now_v7()), sacks))
            .chain([partner(None, 50)])
            .collect();
    });
    let (product_id, period) = (world.soy, ChartPeriod::ThisYear);
    let sales = ReadyChart::SalesByBuyer { product_id, period };

    let bought = of_owner(
        &world,
        ReadyChart::PurchasesByProducer { product_id, period },
    )
    .await;
    let calls = world.sources.calls().len();
    let sold = of_owner(&world, sales).await;
    let asked = world.sources.read(|figures| figures.names_asked.len());
    let mut reader = SourceReader::new(
        world.sources.open(moment()).await.unwrap(),
        world.company_id,
        brasilia_date(moment()),
        Instant::now(),
    );
    let farm = evaluate_chart(&mut reader, &world.owner(), CompanyKind::Farm, &sales)
        .await
        .unwrap();

    assert_eq!(calls, 3);
    assert_eq!(bought.unit, Unit::Sack);
    assert_eq!(
        names(&bought),
        [BarName::Text("João".to_string()), BarName::RemovedPartner]
    );
    assert_eq!(bars(&bought).total, ("140.00", false));
    assert_eq!(
        bars(&bought).period.map(|dates| (dates.from, dates.to)),
        Some((day("2026-01-01"), day("2026-12-31")))
    );
    assert_eq!(names(&sold)[0], BarName::NoPartner);
    assert_eq!(bars(&sold).bars[0].1, "50.00");
    assert_eq!(bars(&sold).rest, Some((3, "6.00")));
    assert_eq!(bars(&sold).total, ("95.00", false));
    assert_eq!(asked, 6);
    assert_eq!((sold.notes, farm.notes), (vec![], vec![Note::FarmOwnStock]));
}

#[tokio::test]
async fn the_scale_the_losses_and_the_inputs_fill_their_months() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.weighed = vec![WeighedMonth {
            month: day("2026-10-01"),
            inbound: grams(500),
            outbound: grams(20) + 30_000,
        }];
        figures.losses = vec![MonthAmount {
            month: day("2026-11-01"),
            amount: grams(3),
        }];
        figures.input_purchases = vec![MonthAmount {
            month: day("2026-06-01"),
            amount: 1_234_567,
        }];
    });

    let scale = of_owner(
        &world,
        ReadyChart::ScaleMovementByMonth {
            months: SIX,
            product_id: world.soy,
        },
    )
    .await;
    let grain = soy_months(world.soy, Some(world.soy_harvest));
    let lost = of_owner(&world, ReadyChart::GrainLossesByMonth(grain)).await;
    let inputs = of_owner(&world, ReadyChart::InputPurchasesByMonth { months: SIX }).await;

    assert_eq!(
        points(&scale, SeriesKey::WeighedIn),
        ["0.00", "0.00", "0.00", "0.00", "500.00", "0.00"]
    );
    assert_eq!(points(&scale, SeriesKey::WeighedOut)[4], "20.50");
    assert_eq!(points(&lost, SeriesKey::Lost)[4..], ["0.00", "3.00"]);
    assert_eq!(lost.notes, [Note::CompanyStock]);
    assert_eq!(points(&inputs, SeriesKey::Inputs)[0], "12345.67");
    assert_eq!(
        (scale.unit, lost.unit, inputs.unit),
        (Unit::Sack, Unit::Sack, Unit::Brl)
    );
    assert_eq!(inputs.chosen, Chosen::default());
}

#[tokio::test]
async fn the_harvested_grain_is_of_one_crop_in_one_harvest_or_in_all_of_them() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.harvested = vec![MonthAmount {
            month: day("2026-10-01"),
            amount: grams(100) + 30_000,
        }];
    });
    let of = |crop, harvest| ReadyChart::HarvestedByMonth {
        crop: Crop::parse(crop).unwrap(),
        harvest,
        months: SIX,
    };

    let every = of_owner(&world, of("soybean", None)).await;
    let calls = world.sources.calls().len();
    let one = of_owner(&world, of("soybean", Some(world.soy_harvest))).await;
    let asked = world.sources.read(|figures| figures.harvests_asked.clone());

    assert_eq!(calls, 2);
    assert_eq!(
        points(&every, SeriesKey::Harvested),
        ["0.00", "0.00", "0.00", "0.00", "100.50", "0.00"]
    );
    assert_eq!((every.unit, every.chosen), (Unit::Sack, Chosen::default()));
    assert!(asked[0].contains(&world.soy_harvest));
    assert_eq!(asked[1], [world.soy_harvest]);
    assert!(matches!(one.chosen.harvest, Some(BarName::Text(_))));
    for (crop, harvest) in [("corn", world.soy_harvest), ("soybean", Uuid::now_v7())] {
        assert_eq!(
            evaluated(&world, &world.owner(), of(crop, Some(harvest))).await,
            Err(CardState::Unavailable(Unavailable::NotFound))
        );
    }
}

#[tokio::test]
async fn the_cost_of_each_field_is_per_hectare_and_never_added_up() {
    let world = World::new();
    let planting = |name: &str, planted_area_m2, applications| PlantingCost {
        planting_id: Uuid::now_v7(),
        field_name: name.to_string(),
        property_name: None,
        planted_area_m2,
        applications,
    };
    let mut plantings = vec![
        planting("Talhão A", 2_420_000, 60_000_000),
        planting("Terço", 30_000, 100),
        planting("Meio", 20_000, 101),
        planting("Sem custo", 10_000, 0),
    ];
    plantings.extend((1..=6).map(|cents| planting("Igual", 10_000, cents * 100)));
    let first = plantings[0].planting_id;
    world.sources.change(|figures| {
        figures.planting_expenses = HashMap::from([(first, 5_340_000)]);
        figures.planting_costs = plantings;
    });
    let harvest = world.soy_harvest;

    let chart = of_owner(&world, ReadyChart::FieldCostPerHectare { harvest }).await;
    let unknown = ReadyChart::FieldCostPerHectare {
        harvest: Uuid::now_v7(),
    };

    assert_eq!(world.sources.calls().len(), 3);
    assert_eq!(chart.unit, Unit::BrlPerHectare);
    assert!(matches!(chart.chosen.harvest, Some(BarName::Text(_))));
    let drawn = bars(&chart);
    let values: Vec<&str> = drawn.bars.iter().map(|(_, value)| *value).collect();
    assert_eq!(
        values,
        [
            "2700.00", "6.00", "5.00", "4.00", "3.00", "2.00", "1.00", "0.51"
        ]
    );
    assert_eq!(names(&chart)[0], BarName::Text("Talhão A".to_string()));
    let Drawing::Bars {
        rest,
        total,
        left_out,
        ..
    } = &chart.drawing
    else {
        unreachable!("bars");
    };
    assert_eq!((rest, total, *left_out), (&None, &None, 2));
    assert_eq!(
        evaluated(&world, &world.owner(), unknown).await,
        Err(CardState::Unavailable(Unavailable::NotFound))
    );
}

#[tokio::test]
async fn the_cost_of_a_field_never_carries_payroll_to_who_cannot_read_it() {
    let world = World::new();
    let planting_id = Uuid::now_v7();
    world.sources.change(|figures| {
        figures.planting_costs = vec![PlantingCost {
            planting_id,
            field_name: "Talhão A".to_string(),
            property_name: None,
            planted_area_m2: 10_000,
            applications: 1_000,
        }];
        figures.planting_expenses = HashMap::from([(planting_id, 500)]);
        figures.planting_payroll = HashMap::from([(planting_id, 9_000)]);
    });
    let card = ReadyChart::FieldCostPerHectare {
        harvest: world.soy_harvest,
    };

    for (permissions, value, notes) in [
        (&["field_cost:read"][..], "15.00", vec![Note::PayrollHidden]),
        (
            &["field_cost:read", "payroll_summary:read"][..],
            "15.00",
            vec![Note::PayrollHidden],
        ),
        (&["field_cost:read", "payroll:read"][..], "105.00", vec![]),
    ] {
        let chart = evaluated(&world, &world.member(permissions), card)
            .await
            .unwrap();

        assert_eq!(bars(&chart).bars[0].1, value);
        assert_eq!(chart.notes, notes);
    }
}

#[tokio::test]
async fn a_field_name_that_repeats_among_the_bars_has_its_property() {
    let world = World::new();
    let planting = |name: &str, property: Option<&str>, applications| PlantingCost {
        planting_id: Uuid::now_v7(),
        field_name: name.to_string(),
        property_name: property.map(str::to_string),
        planted_area_m2: 10_000,
        applications,
    };
    let mut plantings = vec![
        planting("Talhão 1", Some("Paraúna"), 900),
        planting("Talhão 1", Some("Santa Fé"), 800),
        planting("Talhão 1", None, 700),
        planting("Talhão 2", Some("Paraúna"), 600),
        planting("Talhão 2", Some("Santa Fé"), 1),
    ];
    plantings
        .extend((3..=6).map(|number| planting(&format!("Talhão {number}"), Some("Paraúna"), 100)));
    world
        .sources
        .change(|figures| figures.planting_costs = plantings);
    let harvest = world.soy_harvest;

    let chart = of_owner(&world, ReadyChart::FieldCostPerHectare { harvest }).await;

    let shown: Vec<&str> = bars(&chart).bars.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        shown,
        [
            "Talhão 1 · Paraúna",
            "Talhão 1 · Santa Fé",
            "Talhão 1 · Sem propriedade",
            "Talhão 2",
            "Talhão 3",
            "Talhão 4",
            "Talhão 5",
            "Talhão 6",
        ]
    );
}

#[tokio::test]
async fn a_withdrawal_whose_charge_was_canceled_counts_and_a_reversed_one_does_not() {
    let world = World::new();
    let (uncharged, reversed) = (Uuid::now_v7(), Uuid::now_v7());
    let withdrawn = |month, undone_movement, sacks| WithdrawnMonth {
        month: day(month),
        undone_movement,
        quantity: grams(sacks),
    };
    let grain = soy_months(world.soy, Some(world.soy_harvest));
    world
        .sources
        .change(|figures| figures.withdrawn = vec![withdrawn("2026-10-01", None, 100)]);

    let without_undone = of_owner(&world, ReadyChart::WithdrawalsByMonth(grain)).await;
    let calls = world.sources.calls().len();
    world.sources.change(|figures| {
        figures.reversed_movements = HashSet::from([reversed]);
        figures.withdrawn = vec![
            withdrawn("2026-10-01", None, 100),
            withdrawn("2026-10-01", Some(uncharged), 20),
            withdrawn("2026-10-01", Some(reversed), 7),
            withdrawn("2026-11-01", Some(reversed), 9),
        ];
    });
    let chart = of_owner(&world, ReadyChart::WithdrawalsByMonth(grain)).await;

    assert_eq!(calls, 3);
    assert_eq!(world.sources.calls().len(), calls + 4);
    assert_eq!(
        points(&without_undone, SeriesKey::Withdrawn)[4..],
        ["100.00", "0.00"]
    );
    assert_eq!(
        points(&chart, SeriesKey::Withdrawn),
        ["0.00", "0.00", "0.00", "0.00", "120.00", "0.00"]
    );
    assert_eq!(chart.unit, Unit::Sack);
    assert_eq!(
        world
            .sources
            .read(|figures| figures.movements_asked.clone()),
        [[uncharged, reversed, reversed]]
    );
}

#[tokio::test]
async fn the_yield_of_each_field_is_in_sacks_per_hectare_and_never_added_up() {
    let world = World::new();
    let planting = |name: &str, property: &str, planted_area_m2, final_grams| PlantingYield {
        planting_id: Uuid::now_v7(),
        field_name: name.to_string(),
        property_name: Some(property.to_string()),
        planted_area_m2,
        final_grams,
    };
    world.sources.change(|figures| {
        figures.planting_yields = vec![
            planting("Talhão B", "Paraúna", 30_000, 10_000_000),
            planting("Talhão A", "Paraúna", 2_420_000, 871_200_000),
            planting("Talhão B", "Santa Fé", 10_000, 300),
        ];
    });
    let harvest = world.soy_harvest;

    let chart = of_owner(&world, ReadyChart::FieldYieldPerHectare { harvest }).await;

    assert_eq!(world.sources.calls().len(), 2);
    assert_eq!(chart.unit, Unit::SackPerHectare);
    assert_eq!(
        bars(&chart).bars,
        [
            ("Talhão A", "60.00"),
            ("Talhão B · Paraúna", "55.56"),
            ("Talhão B · Santa Fé", "0.01"),
        ]
    );
    assert_eq!((bars(&chart).rest, bars(&chart).total), (None, ("", false)));
}

#[tokio::test]
async fn a_chart_says_how_much_of_it_was_an_encontro() {
    let world = World::new();
    let mut freight = category("Frete", &[("2026-11-01", false, 30_000)]);
    freight.amounts[0].encontro = 12_345;
    expenses(&world, vec![freight]);

    let chart = of_owner(
        &world,
        ReadyChart::ExpensesByCategory {
            period: ChartPeriod::ThisMonth,
        },
    )
    .await;

    assert_eq!(chart.encontro.as_deref(), Some("123.45"));
}
