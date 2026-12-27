#![allow(clippy::arithmetic_side_effects)]

use tokio::time::Instant;

use super::*;
use crate::application::evaluation::card_value::Failure;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::ports::fakes::Figures;
use crate::application::ports::finance_figures::{AccountMonths, CategoryMonths, TradesOfMonth};
use crate::application::usecases::fixtures::{SACK, World, today};
use crate::enterprise::value_objects::card_format::CardFormat;
use crate::enterprise::value_objects::formula::{Params, QuantityUnit, SeasonChoice};
use crate::enterprise::value_objects::metric::Param;
use crate::enterprise::value_objects::ready_chart::Months;
use crate::enterprise::value_objects::unit::Unit;

const MERCHANT: CompanyKind = CompanyKind::GrainMerchant;
const GRAIN: [Metric; 6] = [
    Metric::GrainBought,
    Metric::GrainSold,
    Metric::GrainBoughtValue,
    Metric::GrainSoldValue,
    Metric::MonthPurchasePrice,
    Metric::MonthSalePrice,
];

fn window() -> MonthWindow {
    MonthWindow::ending(today(), Months::Six)
}

/// The month `index` of the window.
fn month(index: usize) -> NaiveDate {
    window().months().nth(index).unwrap()
}

async fn reader(world: &World) -> SourceReader {
    let session = world.sources.open(shared_kernel::now()).await.unwrap();
    SourceReader::new(session, world.company_id, today(), Instant::now())
}

async fn read(
    world: &World,
    actor: &Actor,
    kind: CompanyKind,
    leaves: &[MetricLeaf],
) -> Result<HashMap<MetricLeaf, Vec<Point>>, CardState> {
    let mut reader = reader(world).await;
    figures(&mut reader, actor, kind, leaves, window(), &mut Vec::new()).await
}

fn leaf(metric: Metric, params: Params) -> MetricLeaf {
    MetricLeaf::new(metric, params, "formula").unwrap()
}

fn plain(metric: Metric) -> MetricLeaf {
    leaf(metric, Params::default())
}

fn of_category(id: Uuid) -> MetricLeaf {
    let params = Params {
        category_id: Some(id),
        ..Params::default()
    };
    leaf(Metric::CategoryAmount, params)
}

fn of_account(metric: Metric, id: Uuid) -> MetricLeaf {
    let params = Params {
        account_id: Some(id),
        ..Params::default()
    };
    leaf(metric, params)
}

fn of_grain(metric: Metric, product_id: Uuid, harvest_id: Option<Uuid>) -> MetricLeaf {
    let params = Params {
        product_id: Some(product_id),
        harvest: harvest_id.map(HarvestChoice::Fixed),
        owner: metric.takes(Param::Owner).then_some(StockOwner::Company),
        ..Params::default()
    };
    leaf(metric, params)
}

fn told(points: &[Point]) -> String {
    let points: Vec<String> = points
        .iter()
        .map(|point| match point {
            Ok(amount) => {
                let text = CardFormat::Number.shown(*amount, Unit::None).unwrap();
                let text = text.trim_end_matches('0').trim_end_matches('.');
                text.to_string()
            }
            Err(missing) => format!("{missing:?}"),
        })
        .collect();
    points.join(" ")
}

fn traded(quantity: i128, priced_quantity: i128, priced_value: i128) -> Traded {
    Traded {
        quantity: quantity * SACK,
        priced_quantity: priced_quantity * SACK,
        priced_value,
    }
}

/// Bought in the month 4, half of it priced, and sold in the month 5 without a price.
fn grain(n: i128) -> Figures {
    let trades = |index, bought, sold| TradesOfMonth {
        month: month(index),
        trades: Position { bought, sold },
    };
    Figures {
        trades: vec![
            trades(
                4,
                traded(100 * n, 50 * n, 50 * n * (100 + n) * 100),
                Traded::default(),
            ),
            trades(5, Traded::default(), traded(10 * n, 0, 0)),
        ],
        stock_months: [n, 0, 0, 0, 2 * n, 3 * n].map(|sacks| sacks * SACK).into(),
        board_months: vec![None, None, None, None, None, Some(11_000)],
        ..Figures::default()
    }
}

fn category(name: &str, months: &[(usize, bool, i128)]) -> CategoryMonths {
    CategoryMonths {
        id: Uuid::now_v7(),
        name: name.to_string(),
        is_payroll: false,
        outside: false,
        amounts: months
            .iter()
            .map(|(index, payroll, amount)| CategoryAmount {
                month: month(*index),
                payroll: *payroll,
                amount: *amount,
            })
            .collect(),
    }
}

struct Company {
    world: World,
    diesel: Uuid,
    salaries: Uuid,
}

fn company() -> Company {
    let world = World::new();
    let diesel = category("Diesel", &[(4, false, 10_000), (5, true, 500)]);
    let salaries = CategoryMonths {
        is_payroll: true,
        ..category("Salários", &[(4, true, 8_000)])
    };
    let company = Company {
        diesel: diesel.id,
        salaries: salaries.id,
        world,
    };
    let world = &company.world;
    world.sources.change(|figures| {
        figures.account_months = Some(AccountMonths {
            months: vec![
                AccountMonth {
                    month: month(4),
                    money_in: 50_000,
                    money_out: 80_000,
                    balance: Some(120_000),
                },
                AccountMonth {
                    month: month(5),
                    money_in: 1,
                    money_out: 0,
                    balance: Some(-500),
                },
            ],
            dated_ahead: false,
        });
        figures.categories = vec![
            (CategoryKind::Expense, diesel),
            (CategoryKind::Expense, salaries),
        ];
        figures.grains = [
            ((world.soy, None), 5),
            ((world.soy, Some(world.soy_harvest)), 1),
            ((world.soy, Some(world.old_soy_harvest)), 2),
            ((world.corn, Some(world.corn_first)), 3),
        ]
        .map(|(key, n)| (key, grain(n)))
        .into();
    });
    company
}

#[tokio::test]
async fn two_products_and_two_harvests_are_right_in_one_evaluation() {
    let Company { world, .. } = company();
    let (soy, corn) = (world.soy, world.corn);
    let harvest = Some(world.soy_harvest);
    let old = Some(world.old_soy_harvest);
    let first = Some(world.corn_first);
    let expected = [
        (Metric::GrainBought, corn, first, "0 0 0 0 300 0"),
        (Metric::GrainBought, soy, harvest, "0 0 0 0 100 0"),
        (Metric::GrainBought, soy, old, "0 0 0 0 200 0"),
        (Metric::GrainBought, soy, None, "0 0 0 0 500 0"),
        (Metric::GrainSold, corn, first, "0 0 0 0 0 30"),
        (Metric::Stock, soy, old, "2 0 0 0 4 6"),
        (Metric::Stock, corn, first, "3 0 0 0 6 9"),
    ];
    let leaves = expected.map(|(metric, product, harvest, _)| of_grain(metric, product, harvest));

    let read = read(&world, &world.owner(), MERCHANT, &leaves)
        .await
        .unwrap();

    for (leaf, (.., months)) in leaves.iter().zip(expected) {
        assert_eq!(told(&read[leaf]), months, "{leaf:?}");
    }
    assert_eq!(
        world.sources.calls(),
        [
            "products",
            "harvests",
            "trades_by_month",
            "trades_by_month",
            "trades_by_month",
            "trades_by_month",
            "own_stock_by_month",
            "own_stock_by_month",
        ]
    );
}

#[tokio::test]
async fn each_figure_has_the_value_of_its_ready_made_chart_and_shares_its_reading() {
    let Company {
        world,
        diesel,
        salaries,
    } = company();
    let grain = |metric| of_grain(metric, world.soy, Some(world.soy_harvest));
    let no_purchase = "NoPricedPurchase";
    let no_sale = "NoPricedSale";
    let no_price = "NoBoardPrice";
    let expected = [
        (
            plain(Metric::AccountBalance),
            "NoAccount NoAccount NoAccount NoAccount 1200 -5".to_string(),
        ),
        (plain(Metric::MoneyIn), "0 0 0 0 500 0.01".to_string()),
        (plain(Metric::MoneyOut), "0 0 0 0 800 0".to_string()),
        (
            plain(Metric::ExpensesWithoutPersonnel),
            "0 0 0 0 100 0".to_string(),
        ),
        (
            plain(Metric::ExpensesWithPersonnel),
            "0 0 0 0 180 5".to_string(),
        ),
        (of_category(diesel), "0 0 0 0 100 0".to_string()),
        (of_category(salaries), "0 0 0 0 80 0".to_string()),
        (grain(Metric::GrainBought), "0 0 0 0 100 0".to_string()),
        (grain(Metric::GrainSold), "0 0 0 0 0 10".to_string()),
        (
            grain(Metric::GrainBoughtValue),
            "0 0 0 0 5050 0".to_string(),
        ),
        (grain(Metric::GrainSoldValue), "0 0 0 0 0 0".to_string()),
        (
            grain(Metric::MonthPurchasePrice),
            [
                no_purchase,
                no_purchase,
                no_purchase,
                no_purchase,
                "101",
                no_purchase,
            ]
            .join(" "),
        ),
        (grain(Metric::MonthSalePrice), [no_sale; 6].join(" ")),
        (grain(Metric::Stock), "1 0 0 0 2 3".to_string()),
        (
            of_grain(Metric::BoardPrice, world.corn, None),
            [no_price; 6].join(" "),
        ),
        (
            of_grain(Metric::BoardPrice, world.soy, None),
            [no_price, no_price, no_price, no_price, no_price, "110"].join(" "),
        ),
    ];
    let leaves: Vec<MetricLeaf> = expected.iter().map(|(leaf, _)| *leaf).collect();

    let read = read(&world, &world.owner(), MERCHANT, &leaves)
        .await
        .unwrap();

    for (leaf, months) in &expected {
        assert_eq!(&told(&read[leaf]), months, "{leaf:?}");
    }
    assert_eq!(
        world.sources.calls(),
        [
            "products",
            "harvests",
            "category_by_month",
            "category_by_month",
            "account_months",
            "categories_by_month",
            "trades_by_month",
            "own_stock_by_month",
            "board_prices_by_month",
            "board_prices_by_month",
        ]
    );
}

#[tokio::test]
async fn the_stock_is_read_in_the_unit_and_of_the_owner_of_the_figure() {
    let Company { world, .. } = company();
    let stock = |product_id, owner, unit| {
        let params = Params {
            product_id: Some(product_id),
            owner: Some(owner),
            unit,
            ..Params::default()
        };
        leaf(Metric::Stock, params)
    };
    world.sources.change(|figures| {
        let diesel = Figures {
            stock_months: vec![0, 0, 0, 0, 0, 1_500],
            ..Figures::default()
        };
        figures.grains.insert((world.diesel, None), diesel);
    });
    let kilograms = Some(QuantityUnit::Kilogram);
    let of_others = stock(world.soy, StockOwner::ThirdParties, kilograms);
    let diesel = stock(world.diesel, StockOwner::Company, None);

    let read = read(&world, &world.owner(), MERCHANT, &[of_others, diesel])
        .await
        .unwrap();

    assert_eq!(told(&read[&of_others]), "300 0 0 0 600 900");
    assert_eq!(told(&read[&diesel]), "0 0 0 0 0 1.5");
    let left_out = world
        .sources
        .read(|figures| figures.owners_left_out.clone());
    assert_eq!(left_out, [world.shareholder]);
}

#[tokio::test]
async fn an_id_of_another_company_or_unknown_is_not_found_beside_a_good_figure() {
    let Company { world, .. } = company();
    let there = &world.neighbour;
    let mut wrong = vec![
        of_category(Uuid::now_v7()),
        of_account(Metric::MoneyIn, Uuid::now_v7()),
        of_account(Metric::MoneyOut, Uuid::now_v7()),
        of_account(Metric::AccountBalance, Uuid::now_v7()),
        of_grain(Metric::BoardPrice, there.grain, None),
        of_grain(Metric::Stock, there.fuel, None),
    ];
    for metric in GRAIN.into_iter().chain([Metric::Stock]) {
        wrong.extend([
            of_grain(metric, there.grain, None),
            of_grain(metric, world.soy, Some(there.harvest)),
            of_grain(metric, world.soy, Some(Uuid::now_v7())),
            of_grain(metric, world.soy, Some(world.corn_first)),
        ]);
    }
    wrong.extend(GRAIN.map(|metric| of_grain(metric, world.diesel, None)));
    let good = of_grain(Metric::GrainBought, world.soy, Some(world.soy_harvest));

    for leaf in wrong {
        for leaves in [[good, leaf], [leaf, good]] {
            let refused = read(&world, &world.owner(), MERCHANT, &leaves).await;
            assert_eq!(refused, Err(NOT_FOUND), "{leaf:?}");
        }
    }
    assert!(world.sources.read(|figures| {
        figures
            .grain_asked
            .iter()
            .all(|asked| *asked == (world.soy, Some(world.soy_harvest)))
    }));
}

#[tokio::test]
async fn the_neighbour_reads_none_of_the_figures_of_this_company() {
    let Company { world, diesel, .. } = company();
    let session = world.sources.open(shared_kernel::now()).await.unwrap();
    let company_id = world.neighbour.company_id;
    let mut reader = SourceReader::new(session, company_id, today(), Instant::now());

    for leaf in [
        of_category(diesel),
        of_account(Metric::MoneyIn, world.account),
        of_grain(Metric::GrainBought, world.soy, Some(world.soy_harvest)),
    ] {
        let read = figures(
            &mut reader,
            &world.owner(),
            MERCHANT,
            &[leaf],
            window(),
            &mut Vec::new(),
        )
        .await;
        assert_eq!(read, Err(NOT_FOUND), "{leaf:?}");
    }
}

#[tokio::test]
async fn a_payroll_category_is_refused_before_any_other_figure_is_read() {
    let Company {
        world,
        diesel,
        salaries,
    } = company();
    let member = world.member(&[
        "finance_report:read",
        "category:read",
        "account:read",
        "transaction:read",
    ]);
    world.sources.change(|figures| {
        figures.failing.insert("account_months");
    });
    let leaves = [
        plain(Metric::MoneyIn),
        of_grain(Metric::GrainBought, world.neighbour.grain, None),
        of_category(Uuid::now_v7()),
        of_category(diesel),
        of_category(salaries),
    ];

    let refused = read(&world, &member, MERCHANT, &leaves).await;

    assert_eq!(refused, Err(CardState::NoPermission));
    assert_eq!(
        world.sources.calls(),
        [
            "products",
            "category_by_month",
            "category_by_month",
            "category_by_month"
        ]
    );
    let allowed = read(&world, &member, MERCHANT, &[of_category(diesel)]).await;
    assert_eq!(
        told(&allowed.unwrap()[&of_category(diesel)]),
        "0 0 0 0 100 0"
    );
}

#[tokio::test]
async fn a_category_that_cannot_be_read_fails_the_chart_whatever_the_other_figures_are() {
    let Company { world, diesel, .. } = company();
    world.sources.change(|figures| {
        figures.failing.insert("category_by_month");
    });
    let leaves = [
        of_grain(Metric::GrainBought, world.neighbour.grain, None),
        of_category(diesel),
    ];

    let failed = read(&world, &world.owner(), MERCHANT, &leaves).await;

    assert_eq!(failed, Err(CardState::Failed(Failure::Source)));
    assert_eq!(world.sources.calls(), ["products", "category_by_month"]);
}

#[tokio::test]
async fn a_figure_that_fails_comes_after_one_that_is_not_found() {
    let Company { world, .. } = company();
    world.sources.change(|figures| {
        figures.failing.insert("account_months");
    });
    let money_in = plain(Metric::MoneyIn);
    let unknown = of_grain(Metric::GrainBought, world.neighbour.grain, None);

    let failed = read(&world, &world.owner(), MERCHANT, &[money_in]).await;
    let not_found = read(&world, &world.owner(), MERCHANT, &[money_in, unknown]).await;

    assert_eq!(failed, Err(CardState::Failed(Failure::Source)));
    assert_eq!(not_found, Err(NOT_FOUND));
}

#[tokio::test]
async fn a_refused_figure_stops_the_chart_before_any_reading() {
    let Company { world, .. } = company();
    let bought = of_grain(Metric::GrainBought, world.soy, None);
    let money_in = plain(Metric::MoneyIn);
    let reports = world.member(&["finance_report:read"]);
    for (actor, kind, leaves, expected) in [
        (
            &reports,
            CompanyKind::Farm,
            vec![bought, money_in],
            CardState::NoPermission,
        ),
        (
            &world.owner(),
            CompanyKind::Farm,
            vec![money_in, bought],
            NOT_SERVED,
        ),
        (
            &world.owner(),
            MERCHANT,
            vec![money_in, plain(Metric::CardsOwed)],
            NOT_SERVED,
        ),
    ] {
        assert_eq!(read(&world, actor, kind, &leaves).await, Err(expected));
    }
    assert!(world.sources.calls().is_empty());
}

#[tokio::test]
async fn the_harvest_in_progress_is_not_served_by_month() {
    let Company { world, .. } = company();
    for (harvest, season) in [
        (Some(HarvestChoice::Current), None),
        (None, Some(SeasonChoice::ALL[0])),
    ] {
        let params = Params {
            product_id: Some(world.soy),
            owner: Some(StockOwner::Company),
            harvest,
            season,
            ..Params::default()
        };
        let stock = leaf(Metric::Stock, params);
        let refused = read(&world, &world.owner(), MERCHANT, &[stock]).await;
        assert_eq!(refused, Err(NOT_SERVED));
    }
    assert_eq!(world.sources.calls(), ["products"; 2]);
}

#[tokio::test]
async fn the_board_price_of_a_product_that_is_not_grain_is_not_found() {
    let Company { world, .. } = company();
    let price = of_grain(Metric::BoardPrice, world.diesel, None);

    let refused = read(&world, &world.owner(), MERCHANT, &[price]).await;

    assert_eq!(refused, Err(NOT_FOUND));
    assert_eq!(world.sources.calls(), ["products"]);
}
