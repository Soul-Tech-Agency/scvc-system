use chrono::Utc;
use shared_kernel::value_objects::MovementKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, registered, saved_harvest, saved_product, single};
use crate::application::queries::{
    BalanceKey, find_balances, find_harvests, find_products, find_products_including_removed,
    owner_has_stock,
};
use crate::application::repositories::ProductRepository;
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::infra::database::PgProductRepository;

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_products_and_harvests_return_only_the_company_records(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let elsewhere = saved_product(&pool, diesel(Uuid::now_v7())).await;
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;

    let products = find_products(&pool, company_id, &[grain.id(), elsewhere.id()])
        .await
        .unwrap();
    let harvests = find_harvests(&pool, company_id, &[harvest.id(), Uuid::now_v7()])
        .await
        .unwrap();

    assert_eq!(products.len(), 1);
    assert_eq!(products[0].category, "grain");
    assert_eq!(products[0].subcategory.as_deref(), Some("soybean"));
    assert_eq!(products[0].unit, "kilogram");
    assert_eq!(harvests.len(), 1);
    assert_eq!(harvests[0].crop, "soybean");
    assert!(
        find_products(&pool, company_id, &[])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        find_harvests(&pool, company_id, &[])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_products_including_removed_returns_removed_products_flagged(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let mut fuel = saved_product(&pool, diesel(company_id)).await;
    let elsewhere = saved_product(&pool, diesel(Uuid::now_v7())).await;
    fuel.remove(Utc::now());
    PgProductRepository::new(pool.clone())
        .remove(&fuel, &action(fuel.id()))
        .await
        .unwrap();
    let ids = [grain.id(), fuel.id(), elsewhere.id(), Uuid::now_v7()];

    let mut found = find_products_including_removed(&pool, company_id, &ids)
        .await
        .unwrap();
    found.sort_by_key(|(summary, _)| summary.id);
    let active = find_products(&pool, company_id, &ids).await.unwrap();

    let mut expected = vec![(grain.id(), false), (fuel.id(), true)];
    expected.sort();
    assert_eq!(
        found
            .iter()
            .map(|(summary, removed)| (summary.id, *removed))
            .collect::<Vec<_>>(),
        expected
    );
    let (removed, _) = found.iter().find(|(s, _)| s.id == fuel.id()).unwrap();
    assert_eq!(removed.name, fuel.name());
    assert_eq!(removed.category, fuel.category().as_str());
    assert_eq!(
        active.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![grain.id()]
    );
    assert!(
        find_products_including_removed(&pool, company_id, &[])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn find_balances_answers_every_key_with_zero_when_missing(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let owner = Uuid::now_v7();
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            Some(owner),
            None,
            42,
            0,
        ),
    )
    .await;
    let held = BalanceKey {
        product_id: grain.id(),
        owner_id: Some(owner),
        harvest_id: None,
    };
    let own = BalanceKey {
        product_id: grain.id(),
        owner_id: None,
        harvest_id: None,
    };

    let balances = find_balances(&pool, company_id, &[held, own])
        .await
        .unwrap();
    let other_company = find_balances(&pool, Uuid::now_v7(), &[held]).await.unwrap();

    assert_eq!(balances.get(&held), Some(&42));
    assert_eq!(balances.get(&own), Some(&0));
    assert_eq!(other_company.get(&held), Some(&0));
    assert!(
        find_balances(&pool, company_id, &[])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn owner_has_stock_is_true_only_for_a_balance_other_than_zero(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let holder = Uuid::now_v7();
    let emptied = Uuid::now_v7();
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            grain.id(),
            Some(holder),
            None,
            42,
            0,
        ),
    )
    .await;
    sqlx::query(
        "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
         VALUES ($1, $2, $3, NULL, 0, 0)",
    )
    .bind(company_id)
    .bind(grain.id())
    .bind(emptied)
    .execute(&pool)
    .await
    .unwrap();

    assert!(owner_has_stock(&pool, company_id, holder).await.unwrap());
    assert!(!owner_has_stock(&pool, company_id, emptied).await.unwrap());
    assert!(
        !owner_has_stock(&pool, company_id, Uuid::now_v7())
            .await
            .unwrap()
    );
    assert!(
        !owner_has_stock(&pool, Uuid::now_v7(), holder)
            .await
            .unwrap()
    );
}
