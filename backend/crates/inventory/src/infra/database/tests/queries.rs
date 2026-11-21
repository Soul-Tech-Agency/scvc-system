use shared_kernel::value_objects::MovementKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::{registered, saved_harvest, saved_product, single};
use crate::application::queries::{BalanceKey, find_balances, find_harvests, find_products};
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean};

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
