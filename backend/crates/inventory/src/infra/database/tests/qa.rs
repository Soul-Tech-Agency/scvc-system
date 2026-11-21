use std::time::Duration;

use chrono::Utc;
use shared_kernel::value_objects::MovementKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    action, balance, boxed, done, refusal, registered, saved_harvest, saved_product, single,
};
use crate::application::repositories::{
    HarvestRepository, MovementRepository, ProductRepository, Refusal, WriteExtra, fixed_events,
};
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::infra::database::{PgHarvestRepository, PgMovementRepository, PgProductRepository};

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
    assert_eq!(refusal(result), Some(Refusal::ProductHasStock));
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
    assert_eq!(refusal(result), Some(Refusal::HarvestHasStock));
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
                    .register(
                        vec![entry.clone()],
                        boxed(entry.id()),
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

    let mut costs = Vec::new();
    for task in tasks {
        costs.push(done(task.await.unwrap()).remove(0).lines()[0].cost);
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
    assert_eq!(refusal(result), Some(Refusal::ProductInUse));
    assert!(
        PgProductRepository::new(pool)
            .find_including_removed(company_id, fuel.id())
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_audit_action_sees_the_costs_priced_inside_the_transaction(pool: PgPool) {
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
    let exit = single(MovementKind::Exit, company_id, fuel.id(), None, None, -1, 0);
    let exit_id = exit.id();
    let audited: crate::application::repositories::MovementAction =
        Box::new(move |saved: &[crate::enterprise::entities::Movement]| {
            action(exit_id).after(serde_json::json!({ "cost": saved[0].lines()[0].cost }))
        });

    done(
        PgMovementRepository::new(pool.clone())
            .register(
                vec![exit],
                audited,
                fixed_events(vec![]),
                WriteExtra::default(),
            )
            .await,
    );

    let after: serde_json::Value = sqlx::query_scalar(
        "SELECT payload->'payload'->'after' FROM outbox.events \
         WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'entity_id' = $1",
    )
    .bind(exit_id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(after, serde_json::json!({ "cost": -33 }));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn renaming_to_a_name_in_use_is_refused_and_writes_nothing(pool: PgPool) {
    let company_id = Uuid::now_v7();
    saved_product(&pool, diesel(company_id)).await;
    let mut other = saved_product(&pool, soybean(company_id)).await;
    other.rename("Diesel S10").unwrap();
    let repository = PgProductRepository::new(pool.clone());

    let result = repository.update(&other, &action(other.id())).await;

    assert_eq!(refusal(result), Some(Refusal::ProductNameInUse));
    let stored = repository
        .find_by_id(company_id, other.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.name(), "Soja");
    let actions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE payload->'payload'->>'entity_id' = $1",
    )
    .bind(other.id().to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(actions, 1);
}
