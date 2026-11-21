use std::time::Duration;

use chrono::Utc;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{DomainError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, balance, registered, saved_harvest, saved_product, single};
use crate::application::repositories::{HarvestRepository, MovementRepository, ProductRepository};
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::infra::database::{PgHarvestRepository, PgMovementRepository, PgProductRepository};

fn rule<T>(result: &Result<T, UseCaseError>) -> Option<&'static str> {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => Some(code),
        _ => None,
    }
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn product_remove_waits_for_a_movement_in_progress_and_then_sees_its_stock(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let mut movement = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM inventory.products WHERE id = $1 FOR SHARE")
        .bind(fuel.id())
        .execute(&mut *movement)
        .await
        .unwrap();
    let remove = {
        let pool = pool.clone();
        let mut removed = fuel.clone();
        removed.remove(Utc::now());
        tokio::spawn(async move {
            PgProductRepository::new(pool)
                .remove(&removed, &action(removed.id()))
                .await
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!remove.is_finished());

    sqlx::query(
        "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
         VALUES ($1, $2, NULL, NULL, 5, 50)",
    )
    .bind(company_id)
    .bind(fuel.id())
    .execute(&mut *movement)
    .await
    .unwrap();
    movement.commit().await.unwrap();

    let result = remove.await.unwrap();
    assert_eq!(rule(&result), Some("product_has_stock"));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn harvest_remove_waits_for_a_movement_in_progress_and_then_sees_its_stock(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    let mut movement = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM inventory.harvests WHERE id = $1 FOR SHARE")
        .bind(harvest.id())
        .execute(&mut *movement)
        .await
        .unwrap();
    let remove = {
        let pool = pool.clone();
        let mut removed = harvest.clone();
        removed.remove(Utc::now());
        tokio::spawn(async move {
            PgHarvestRepository::new(pool)
                .remove(&removed, &action(removed.id()))
                .await
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!remove.is_finished());

    sqlx::query(
        "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
         VALUES ($1, $2, NULL, $3, 1000, 0)",
    )
    .bind(company_id)
    .bind(grain.id())
    .bind(harvest.id())
    .execute(&mut *movement)
    .await
    .unwrap();
    movement.commit().await.unwrap();

    let result = remove.await.unwrap();
    assert_eq!(rule(&result), Some("harvest_has_stock"));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn concurrent_entries_into_a_new_balance_add_up(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let tasks: Vec<_> = (0..10)
        .map(|_| {
            let pool = pool.clone();
            let entry = single(MovementKind::Entry, company_id, fuel.id(), None, None, 3, 7);
            tokio::spawn(async move {
                PgMovementRepository::new(pool)
                    .register(vec![entry.clone()], &action(entry.id()), &[])
                    .await
            })
        })
        .collect();

    for task in tasks {
        task.await.unwrap().unwrap();
    }

    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None).await,
        Some((30, 70))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn concurrent_exits_split_the_whole_value_without_leftover(pool: PgPool) {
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
            100,
        ),
    )
    .await;
    let tasks: Vec<_> = (0..3)
        .map(|_| {
            let pool = pool.clone();
            let exit = single(MovementKind::Exit, company_id, fuel.id(), None, None, -1, 0);
            tokio::spawn(async move {
                PgMovementRepository::new(pool)
                    .register(vec![exit.clone()], &action(exit.id()), &[])
                    .await
                    .unwrap()
                    .remove(0)
            })
        })
        .collect();

    let mut costs = Vec::new();
    for task in tasks {
        costs.push(task.await.unwrap().lines()[0].cost);
    }
    costs.sort();

    assert_eq!(costs.iter().sum::<i64>(), -100);
    assert_eq!(costs, vec![-34, -33, -33]);
    let stored: Vec<i64> = sqlx::query_scalar(
        "SELECT cost FROM inventory.movement_lines WHERE product_id = $1 AND quantity < 0 ORDER BY cost",
    )
    .bind(fuel.id())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(stored, costs);
    assert_eq!(
        balance(&pool, company_id, fuel.id(), None, None).await,
        Some((0, 0))
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_product_purge_waits_for_a_movement_in_progress_and_then_sees_it(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let entry = single(
        MovementKind::Entry,
        company_id,
        fuel.id(),
        None,
        None,
        1,
        10,
    );
    let mut movement = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM inventory.products WHERE id = $1 FOR SHARE")
        .bind(fuel.id())
        .execute(&mut *movement)
        .await
        .unwrap();
    let purge = {
        let pool = pool.clone();
        let product = fuel.clone();
        tokio::spawn(async move {
            PgProductRepository::new(pool)
                .purge(&product, &action(product.id()), &[])
                .await
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!purge.is_finished());

    sqlx::query(
        "INSERT INTO inventory.movements (id, company_id, kind, origin, occurred_at, created_at) \
         VALUES ($1, $2, 'entry', 'manual', now(), now())",
    )
    .bind(entry.id())
    .bind(company_id)
    .execute(&mut *movement)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO inventory.movement_lines (movement_id, line, company_id, product_id, quantity, cost, occurred_at, created_at) \
         VALUES ($1, 1, $2, $3, 1, 10, now(), now())",
    )
    .bind(entry.id())
    .bind(company_id)
    .bind(fuel.id())
    .execute(&mut *movement)
    .await
    .unwrap();
    movement.commit().await.unwrap();

    let result = purge.await.unwrap();
    assert_eq!(rule(&result), Some("product_in_use"));
    assert!(
        PgProductRepository::new(pool)
            .find_including_removed(company_id, fuel.id())
            .await
            .unwrap()
            .is_some()
    );
}
