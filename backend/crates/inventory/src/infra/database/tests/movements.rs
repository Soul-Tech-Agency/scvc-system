use std::sync::Arc;

use chrono::Utc;
use shared_kernel::PageRequest;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    balance, boxed, done, outbox_types, refusal, registered, saved_harvest, saved_product, single,
};
use crate::application::ports::fakes::FakeDirectory;
use crate::application::repositories::{MovementFilter, MovementRepository};
use crate::application::repositories::{Outcome, Refusal, WriteExtra, fixed_events};
use crate::application::usecases::movement::reverse::{
    ReverseMovementRequest, ReverseMovementUseCase,
};
use crate::application::usecases::support::owner;
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::enterprise::entities::{Movement, MovementDraft, MovementLine};
use crate::enterprise::value_objects::MovementOrigin;
use crate::infra::database::{PgMovementRepository, PgProductRepository};

fn transfer(
    purpose: Option<TransferPurpose>,
    origin: MovementLine,
    destination: MovementLine,
) -> Movement {
    Movement::new(
        MovementDraft {
            company_id: origin.company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Manual,
            transfer_purpose: purpose,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now() - chrono::Duration::minutes(1),
            grain: false,
            lines: vec![origin, destination],
        },
        Utc::now(),
    )
    .unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn entries_and_an_exit_follow_the_average_cost_of_the_doc(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            2_000_000,
            1_200_000,
        ),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            1_000_000,
            630_000,
        ),
    )
    .await;

    let exit = registered(
        &pool,
        single(
            MovementKind::Exit,
            company_id,
            fuel.id(),
            None,
            None,
            -1_200_000,
            0,
        ),
    )
    .await;

    assert_eq!(exit.lines()[0].cost, -732_000);
    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None).await,
        Some((1_800_000, 1_098_000))
    );
    let stored: i64 =
        sqlx::query_scalar("SELECT cost FROM inventory.movement_lines WHERE movement_id = $1")
            .bind(exit.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, -732_000);
    assert_eq!(outbox_types(&pool).await.len(), 4);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_last_unit_out_zeroes_the_value(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            3,
            10,
        ),
    )
    .await;

    let exit = registered(
        &pool,
        single(MovementKind::Exit, company_id, fuel.id(), None, None, -3, 0),
    )
    .await;

    assert_eq!(exit.lines()[0].cost, -10);
    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None).await,
        Some((0, 0))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn an_exit_without_stock_writes_nothing(pool: PgPool) {
    let repository = PgMovementRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            5,
            50,
        ),
    )
    .await;
    let exit = single(MovementKind::Exit, company_id, fuel.id(), None, None, -6, 0);

    let result = repository
        .register(
            vec![exit.clone()],
            boxed(exit.id()),
            fixed_events(vec![]),
            WriteExtra::default(),
        )
        .await;

    assert_eq!(refusal(result), Some(Refusal::InsufficientStock));
    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None).await,
        Some((5, 50))
    );
    assert!(
        repository
            .find_visible(company_id, exit.id())
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(outbox_types(&pool).await.len(), 2);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn concurrent_exits_never_take_more_than_the_balance(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            10,
            100,
        ),
    )
    .await;
    let tasks: Vec<_> = (0..4)
        .map(|_| {
            let pool = pool.clone();
            let exit = single(MovementKind::Exit, company_id, fuel.id(), None, None, -4, 0);
            tokio::spawn(async move {
                PgMovementRepository::new(pool)
                    .register(
                        vec![exit.clone()],
                        boxed(exit.id()),
                        fixed_events(vec![]),
                        WriteExtra::default(),
                    )
                    .await
            })
        })
        .collect();

    let mut ok = 0;
    for task in tasks {
        let result = task.await.unwrap();
        if matches!(result, Ok(Outcome::Done(_))) {
            ok += 1;
        } else {
            assert_eq!(refusal(result), Some(Refusal::InsufficientStock));
        }
    }

    assert_eq!(ok, 2);
    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None).await,
        Some((2, 20))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn opposite_transfers_at_the_same_time_do_not_deadlock(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let partner = Uuid::now_v7();
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            100,
            1_000,
        ),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            Some(partner),
            None,
            100,
            1_000,
        ),
    )
    .await;
    let tasks: Vec<_> = (0..10)
        .map(|n| {
            let pool = pool.clone();
            let (from, to) = if n % 2 == 0 {
                (None, Some(partner))
            } else {
                (Some(partner), None)
            };
            let movement = transfer(
                Some(TransferPurpose::Correction),
                MovementLine::new(1, company_id, fuel.id(), from, None, -1, 0),
                MovementLine::new(2, company_id, fuel.id(), to, None, 1, 0),
            );
            tokio::spawn(async move {
                PgMovementRepository::new(pool)
                    .register(
                        vec![movement.clone()],
                        boxed(movement.id()),
                        fixed_events(vec![]),
                        WriteExtra::default(),
                    )
                    .await
            })
        })
        .collect();

    for task in tasks {
        done(task.await.unwrap());
    }

    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None)
            .await
            .map(|b| b.0),
        Some(100)
    );
    assert_eq!(
        balance(&pool, company_id, fuel.id(), Some(partner), None)
            .await
            .map(|b| b.0),
        Some(100)
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn grain_balances_match_null_owner_and_harvest(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            None,
            None,
            10,
            0,
        ),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            None,
            None,
            5,
            0,
        ),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            None,
            Some(harvest.id()),
            7,
            0,
        ),
    )
    .await;

    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM inventory.stock_balances WHERE product_id = $1")
            .bind(grain.id())
            .fetch_one(&pool)
            .await
            .unwrap();

    assert_eq!(count, 2);
    assert_eq!(
        balance(&pool, company_id, grain.id(), None, None).await,
        Some((15, 0))
    );
    assert_eq!(
        balance(&pool, company_id, grain.id(), None, Some(harvest.id())).await,
        Some((7, 0))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_transfer_between_companies_is_visible_in_both_and_listed_with_filters(pool: PgPool) {
    let repository = PgMovementRepository::new(pool.clone());
    let origin = Uuid::now_v7();
    let destination = Uuid::now_v7();
    let here = saved_product(&pool, diesel(origin)).await;
    let there = saved_product(&pool, diesel(destination)).await;
    registered(
        &pool,
        single(MovementKind::Entry, origin, here.id(), None, None, 10, 100),
    )
    .await;
    let moved = registered(
        &pool,
        transfer(
            None,
            MovementLine::new(1, origin, here.id(), None, None, -4, 0),
            MovementLine::new(2, destination, there.id(), None, None, 4, 0),
        ),
    )
    .await;
    let page = PageRequest::new(None, None).unwrap();

    let seen_there = repository
        .find_visible(destination, moved.id())
        .await
        .unwrap();
    let listed_there = repository
        .list(destination, &MovementFilter::default(), &page)
        .await
        .unwrap();
    let transfers_here = repository
        .list(
            origin,
            &MovementFilter {
                kind: Some(MovementKind::Transfer),
                product_id: Some(here.id()),
                ..MovementFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let stranger = repository
        .find_visible(Uuid::now_v7(), moved.id())
        .await
        .unwrap();

    assert_eq!(seen_there, Some(moved.clone()));
    assert_eq!(listed_there.items, vec![moved.clone()]);
    assert_eq!(transfers_here.items, vec![moved]);
    assert_eq!(transfers_here.total, 1);
    assert!(stranger.is_none());
    assert_eq!(
        balance(&pool, destination, there.id(), None, None).await,
        Some((4, 40))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_movement_is_reversed_only_once(pool: PgPool) {
    let repository = PgMovementRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let partner = Uuid::now_v7();
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            3,
            10,
        ),
    )
    .await;
    let sale = registered(
        &pool,
        transfer(
            Some(TransferPurpose::Sale),
            MovementLine::new(1, company_id, fuel.id(), None, None, -1, 0),
            MovementLine::new(2, company_id, fuel.id(), Some(partner), None, 1, 0),
        ),
    )
    .await;

    let first = sale.reversal(Utc::now());
    done(
        repository
            .register(
                vec![first.clone()],
                boxed(first.id()),
                fixed_events(vec![]),
                WriteExtra::default(),
            )
            .await,
    );
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            Some(partner),
            None,
            1,
            0,
        ),
    )
    .await;
    let second = sale.reversal(Utc::now());
    let again = repository
        .register(
            vec![second.clone()],
            boxed(second.id()),
            fixed_events(vec![]),
            WriteExtra::default(),
        )
        .await;

    assert!(repository.is_reversed(sale.id()).await.unwrap());
    assert_eq!(refusal(again), Some(Refusal::NotReversible));
    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None).await,
        Some((3, 10))
    );
    assert_eq!(
        repository
            .find_by_origin(company_id, MovementOrigin::Reversal(sale.id()))
            .await
            .unwrap(),
        vec![first]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_movement_on_a_removed_product_is_a_conflict(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE id = $1")
        .bind(fuel.id())
        .execute(&pool)
        .await
        .unwrap();
    let entry = single(MovementKind::Entry, company_id, fuel.id(), None, None, 1, 0);

    let result = PgMovementRepository::new(pool.clone())
        .register(
            vec![entry.clone()],
            boxed(entry.id()),
            fixed_events(vec![]),
            WriteExtra::default(),
        )
        .await;

    assert_eq!(refusal(result), Some(Refusal::ProductNotFound));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_line_never_points_at_a_product_of_another_company(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let elsewhere = saved_product(&pool, diesel(Uuid::now_v7())).await;
    let movement_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO inventory.movements (id, company_id, kind, origin, occurred_at, created_at) \
         VALUES ($1, $2, 'entry', 'manual', now(), now())",
    )
    .bind(movement_id)
    .bind(company_id)
    .execute(&pool)
    .await
    .unwrap();

    let line = sqlx::query(
        "INSERT INTO inventory.movement_lines (movement_id, line, company_id, product_id, quantity, cost, occurred_at, created_at) \
         VALUES ($1, 1, $2, $3, 1, 0, now(), now())",
    )
    .bind(movement_id)
    .bind(company_id)
    .bind(elsewhere.id())
    .execute(&pool)
    .await;

    assert!(line.is_err());
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn concurrent_transfers_into_a_new_balance_all_land(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let (first, second, target) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            Some(first),
            None,
            50,
            500,
        ),
    )
    .await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            Some(second),
            None,
            50,
            500,
        ),
    )
    .await;
    let tasks: Vec<_> = (0..10)
        .map(|n| {
            let pool = pool.clone();
            let from = if n % 2 == 0 { first } else { second };
            let movement = transfer(
                Some(TransferPurpose::Correction),
                MovementLine::new(1, company_id, fuel.id(), Some(from), None, -1, 0),
                MovementLine::new(2, company_id, fuel.id(), Some(target), None, 1, 0),
            );
            tokio::spawn(async move {
                PgMovementRepository::new(pool)
                    .register(
                        vec![movement.clone()],
                        boxed(movement.id()),
                        fixed_events(vec![]),
                        WriteExtra::default(),
                    )
                    .await
            })
        })
        .collect();

    for task in tasks {
        done(task.await.unwrap());
    }

    assert_eq!(
        balance(&pool, company_id, fuel.id(), Some(target), None).await,
        Some((10, 100))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_line_cost_never_has_the_opposite_sign_of_its_quantity(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let entry = registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            5,
            50,
        ),
    )
    .await;

    let flipped =
        sqlx::query("UPDATE inventory.movement_lines SET cost = -50 WHERE movement_id = $1")
            .bind(entry.id())
            .execute(&pool)
            .await;

    assert!(flipped.is_err());
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_sum_beyond_bigint_is_refused_instead_of_failing(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    registered(
        &pool,
        single(MovementKind::Entry, company_id, fuel.id(), None, None, 1, 0),
    )
    .await;
    sqlx::query("UPDATE inventory.stock_balances SET quantity = $2 WHERE product_id = $1")
        .bind(fuel.id())
        .bind(i64::MAX - 5)
        .execute(&pool)
        .await
        .unwrap();
    let entry = single(
        MovementKind::Entry,
        company_id,
        fuel.id(),
        None,
        None,
        10,
        0,
    );

    let result = PgMovementRepository::new(pool.clone())
        .register(
            vec![entry.clone()],
            boxed(entry.id()),
            fixed_events(vec![]),
            WriteExtra::default(),
        )
        .await;

    assert_eq!(refusal(result), Some(Refusal::TooLarge));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn reads_fill_reversed_by_and_filter_the_own_stock(pool: PgPool) {
    use crate::application::repositories::{StockBalanceFilter, StockBalanceRepository};
    use crate::infra::database::PgStockBalanceRepository;

    let repository = PgMovementRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let partner = Uuid::now_v7();
    let own = registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            3,
            10,
        ),
    )
    .await;
    let theirs = registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            Some(partner),
            None,
            2,
            0,
        ),
    )
    .await;
    let sale = registered(
        &pool,
        transfer(
            Some(TransferPurpose::Sale),
            MovementLine::new(1, company_id, fuel.id(), None, None, -1, 0),
            MovementLine::new(2, company_id, fuel.id(), Some(partner), None, 1, 0),
        ),
    )
    .await;
    let reversal = sale.reversal(Utc::now());
    done(
        repository
            .register(
                vec![reversal.clone()],
                boxed(reversal.id()),
                fixed_events(vec![]),
                WriteExtra::default(),
            )
            .await,
    );
    let page = PageRequest::new(None, None).unwrap();

    let got = repository
        .find_visible(company_id, sale.id())
        .await
        .unwrap()
        .unwrap();
    let all = repository
        .list(company_id, &MovementFilter::default(), &page)
        .await
        .unwrap();
    let own_stock = repository
        .list(
            company_id,
            &MovementFilter {
                own_stock: true,
                ..MovementFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let balances = PgStockBalanceRepository::new(pool.clone())
        .list(
            company_id,
            &StockBalanceFilter {
                own_stock: true,
                ..StockBalanceFilter::default()
            },
            &page,
        )
        .await
        .unwrap();

    assert_eq!(got.reversed_by(), Some(reversal.id()));
    let reversed_by: Vec<_> = all
        .items
        .iter()
        .map(|m| (m.id(), m.reversed_by()))
        .collect();
    assert_eq!(
        reversed_by,
        vec![
            (reversal.id(), None),
            (sale.id(), Some(reversal.id())),
            (theirs.id(), None),
            (own.id(), None),
        ]
    );
    let own_ids: Vec<_> = own_stock.items.iter().map(Movement::id).collect();
    assert_eq!(own_ids, vec![reversal.id(), sale.id(), own.id()]);
    assert_eq!(own_stock.total, 3);
    assert_eq!(balances.total, 1);
    assert_eq!(balances.items[0].owner_id, None);
    assert_eq!(balances.items[0].quantity, 3);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn own_stock_and_reversed_by_follow_each_company_of_a_transfer_between_companies(
    pool: PgPool,
) {
    use crate::application::repositories::{StockBalanceFilter, StockBalanceRepository};
    use crate::infra::database::PgStockBalanceRepository;

    let repository = PgMovementRepository::new(pool.clone());
    let origin_company = Uuid::now_v7();
    let destination_company = Uuid::now_v7();
    let partner = Uuid::now_v7();
    let origin_fuel = saved_product(&pool, diesel(origin_company)).await;
    let destination_fuel = saved_product(&pool, diesel(destination_company)).await;
    let entry = registered(
        &pool,
        single(
            MovementKind::Entry,
            origin_company,
            origin_fuel.id(),
            None,
            None,
            5,
            50,
        ),
    )
    .await;
    let moved = registered(
        &pool,
        transfer(
            None,
            MovementLine::new(1, origin_company, origin_fuel.id(), None, None, -2, 0),
            MovementLine::new(
                2,
                destination_company,
                destination_fuel.id(),
                Some(partner),
                None,
                2,
                0,
            ),
        ),
    )
    .await;
    let reversal = moved.reversal(Utc::now());
    done(
        repository
            .register(
                vec![reversal.clone()],
                boxed(reversal.id()),
                fixed_events(vec![]),
                WriteExtra::default(),
            )
            .await,
    );
    let page = PageRequest::new(None, None).unwrap();
    let own = MovementFilter {
        own_stock: true,
        ..MovementFilter::default()
    };

    let origin_own = repository.list(origin_company, &own, &page).await.unwrap();
    let destination_own = repository
        .list(destination_company, &own, &page)
        .await
        .unwrap();
    let destination_all = repository
        .list(destination_company, &MovementFilter::default(), &page)
        .await
        .unwrap();
    let seen_by_destination = repository
        .find_visible(destination_company, moved.id())
        .await
        .unwrap()
        .unwrap();
    let destination_balances = PgStockBalanceRepository::new(pool.clone())
        .list(
            destination_company,
            &StockBalanceFilter {
                own_stock: true,
                ..StockBalanceFilter::default()
            },
            &page,
        )
        .await
        .unwrap();

    let ids: Vec<_> = origin_own.items.iter().map(Movement::id).collect();
    assert_eq!(ids, vec![reversal.id(), moved.id(), entry.id()]);
    assert_eq!(origin_own.total, 3);
    assert!(destination_own.items.is_empty());
    assert_eq!(destination_own.total, 0);
    let reversed_by: Vec<_> = destination_all
        .items
        .iter()
        .map(|m| (m.id(), m.reversed_by()))
        .collect();
    assert_eq!(
        reversed_by,
        vec![(reversal.id(), None), (moved.id(), Some(reversal.id()))]
    );
    assert_eq!(seen_by_destination.reversed_by(), Some(reversal.id()));
    assert_eq!(destination_balances.total, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_movement_is_not_reversed_when_its_owner_was_purged_but_is_when_only_removed(
    pool: PgPool,
) {
    let repository = PgMovementRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let partner = Uuid::now_v7();
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            fuel.id(),
            None,
            None,
            3,
            10,
        ),
    )
    .await;
    let sale = registered(
        &pool,
        transfer(
            Some(TransferPurpose::Sale),
            MovementLine::new(1, company_id, fuel.id(), None, None, -1, 0),
            MovementLine::new(2, company_id, fuel.id(), Some(partner), None, 1, 0),
        ),
    )
    .await;
    let directory = FakeDirectory::new();
    let usecase = ReverseMovementUseCase::new(
        Arc::new(PgMovementRepository::new(pool.clone())),
        Arc::new(PgProductRepository::new(pool.clone())),
        directory.clone(),
    );

    let purged = usecase
        .handle(&owner(company_id), ReverseMovementRequest { id: sale.id() })
        .await;
    let purged_reversed = repository.is_reversed(sale.id()).await.unwrap();
    let purged_balance = balance(&pool, company_id, fuel.id(), Some(partner), None).await;
    directory.add_partner(company_id, partner);
    directory.remove_partner(company_id, partner);
    let removed = usecase
        .handle(&owner(company_id), ReverseMovementRequest { id: sale.id() })
        .await;

    assert!(matches!(purged, Err(UseCaseError::NotFound("partner"))));
    assert!(!purged_reversed);
    assert_eq!(purged_balance.map(|b| b.0), Some(1));
    assert!(removed.is_ok());
    assert!(repository.is_reversed(sale.id()).await.unwrap());
}
