use super::*;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::ports::fakes::Figures;
use crate::application::ports::finance_figures::Traded;
use crate::application::usecases::fixtures::{World, today};
use crate::enterprise::value_objects::ready_chart::Months;

fn windows() -> [MonthWindow; 2] {
    [Months::Six, Months::Twelve].map(|months| MonthWindow::ending(today(), months))
}

async fn reader(world: &World) -> SourceReader {
    let session = world.sources.open(shared_kernel::now()).await.unwrap();
    SourceReader::new(session, world.company_id, today(), Instant::now())
}

fn category(name: &str) -> CategoryMonths {
    CategoryMonths {
        id: Uuid::now_v7(),
        name: name.to_string(),
        is_payroll: false,
        outside: false,
        amounts: Vec::new(),
    }
}

#[tokio::test]
async fn the_months_of_the_accounts_are_read_once_for_each_account_and_window() {
    let world = World::new();
    world
        .sources
        .change(|figures| figures.account_months = Some(AccountMonths::default()));
    let unknown = Some(Uuid::now_v7());
    let mut reader = reader(&world).await;

    for _ in 0..2 {
        for window in windows() {
            for (account_id, expected) in [
                (None, Ok(AccountMonths::default())),
                (Some(world.account), Ok(AccountMonths::default())),
                (unknown, Err(AccountProblem::NotFound)),
            ] {
                let read = reader.account_months(account_id, window).await;
                assert_eq!(read, Ok(expected));
            }
        }
    }

    assert_eq!(world.sources.calls(), ["account_months"; 6]);
}

#[tokio::test]
async fn the_trades_are_read_once_for_each_product_harvest_and_window() {
    let world = World::new();
    let trades = |quantity| {
        vec![TradesOfMonth {
            month: today(),
            trades: Position {
                bought: Traded {
                    quantity,
                    ..Traded::default()
                },
                ..Position::default()
            },
        }]
    };
    let asked = [
        (world.soy, None),
        (world.soy, Some(world.soy_harvest)),
        (world.soy, Some(world.old_soy_harvest)),
        (world.corn, None),
    ];
    world.sources.change(|figures| {
        figures.grains = asked
            .into_iter()
            .zip(1..)
            .map(|(key, quantity)| {
                let figures = Figures {
                    trades: trades(quantity),
                    ..Figures::default()
                };
                (key, figures)
            })
            .collect();
    });
    let mut reader = reader(&world).await;

    for _ in 0..2 {
        for window in windows() {
            for ((product_id, harvest_id), quantity) in asked.into_iter().zip(1..) {
                let read = reader.trades_by_month(product_id, harvest_id, window).await;
                assert_eq!(read, Ok(trades(quantity)));
            }
        }
    }

    assert_eq!(world.sources.calls(), ["trades_by_month"; 8]);
}

#[tokio::test]
async fn the_categories_are_read_once_for_each_kind_category_and_window() {
    let world = World::new();
    let (expense, income) = (category("Diesel"), category("Venda"));
    world.sources.change(|figures| {
        figures.categories = vec![
            (CategoryKind::Expense, expense.clone()),
            (CategoryKind::Income, income.clone()),
        ];
    });
    let mut reader = reader(&world).await;

    for _ in 0..2 {
        for window in windows() {
            for (kind, category) in [
                (CategoryKind::Expense, &expense),
                (CategoryKind::Income, &income),
            ] {
                let every = reader.categories_by_month(kind, window).await;
                assert_eq!(every, Ok(vec![category.clone()]));
                let one = reader.category_by_month(category.id, window).await;
                assert_eq!(one, Ok(Some(category.clone())));
            }
        }
    }

    let calls = world.sources.calls();
    assert_eq!(calls.len(), 8, "{calls:?}");
}

#[tokio::test]
async fn a_reading_that_failed_is_not_asked_again() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.failing.insert("trades_by_month");
    });
    let mut reader = reader(&world).await;

    for _ in 0..2 {
        let [window, _] = windows();
        let read = reader.trades_by_month(world.soy, None, window).await;
        assert_eq!(read, Err(Failure::Source));
    }

    assert_eq!(world.sources.calls(), ["trades_by_month"]);
}
