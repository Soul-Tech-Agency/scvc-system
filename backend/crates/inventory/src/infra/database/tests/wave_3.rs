use chrono::Utc;
use shared_kernel::PageRequest;
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, done, refusal, saved_harvest, saved_product};
use crate::application::repositories::{
    HarvestFilter, HarvestRepository, ProductFilter, ProductRepository, Refusal,
    StockBalanceFilter, StockBalanceRepository,
};
use crate::enterprise::entities::Product;
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::infra::database::{PgHarvestRepository, PgProductRepository, PgStockBalanceRepository};

fn named(company_id: Uuid, name: &str) -> Product {
    let model = diesel(company_id);
    Product::new(company_id, name, model.category(), model.unit()).unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_new_product_name_is_compared_ignoring_case_accents_punctuation_and_spaces(pool: PgPool) {
    let repository = PgProductRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let first = saved_product(&pool, named(company_id, "Óleo Diesel")).await;
    saved_product(&pool, named(company_id, "Diesel S10")).await;
    let mut other = saved_product(&pool, named(company_id, "Gasolina")).await;

    let same = named(company_id, "oleo  DIESEL");
    let same_result = repository.register(&same, &action(same.id())).await;
    let punctuation = named(company_id, "Óleo-Diesel!");
    let punctuation_result = repository
        .register(&punctuation, &action(punctuation.id()))
        .await;
    let hyphen = named(company_id, "Diesel S-10");
    let hyphen_result = repository.register(&hyphen, &action(hyphen.id())).await;
    let joined = named(company_id, "ÓleoDiesel");
    let joined_result = repository.register(&joined, &action(joined.id())).await;
    other.rename("ÓLEO diesel").unwrap();
    let rename_result = repository.update(&other, &action(other.id())).await;

    assert_eq!(refusal(same_result), Some(Refusal::ProductNameInUse));
    assert_eq!(refusal(punctuation_result), Some(Refusal::ProductNameInUse));
    assert_eq!(refusal(hyphen_result), Some(Refusal::ProductNameInUse));
    assert_eq!(refusal(joined_result), Some(Refusal::ProductNameInUse));
    assert_eq!(refusal(rename_result), Some(Refusal::ProductNameInUse));
    assert!(
        repository
            .exists_name(company_id, "OLEO DIESEL", None)
            .await
            .unwrap()
    );
    assert!(
        !repository
            .exists_name(company_id, "oleo diesel", Some(first.id()))
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn ids_return_removed_products_and_harvests_too(pool: PgPool) {
    let products = PgProductRepository::new(pool.clone());
    let harvests = PgHarvestRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let kept = saved_product(&pool, soybean(company_id)).await;
    let mut removed = saved_product(&pool, diesel(company_id)).await;
    removed.remove(Utc::now());
    done(products.remove(&removed, &action(removed.id())).await);
    let stranger = saved_product(&pool, soybean(Uuid::now_v7())).await;
    let mut harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    harvest.remove(Utc::now());
    done(harvests.remove(&harvest, &action(harvest.id())).await);
    let page = PageRequest::new(None, None).unwrap();

    let listed = products
        .list(company_id, &ProductFilter::default(), &page)
        .await
        .unwrap();
    let by_ids = products
        .list(
            company_id,
            &ProductFilter {
                ids: Some(vec![kept.id(), removed.id(), stranger.id()]),
                ..ProductFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let harvests_listed = harvests
        .list(company_id, &HarvestFilter::default(), &page)
        .await
        .unwrap();
    let harvests_by_ids = harvests
        .list(
            company_id,
            &HarvestFilter {
                ids: Some(vec![harvest.id()]),
                ..HarvestFilter::default()
            },
            &page,
        )
        .await
        .unwrap();

    assert_eq!(listed.items, vec![kept.clone()]);
    assert_eq!(by_ids.total, 2);
    assert_eq!(by_ids.items, vec![removed, kept]);
    assert!(harvests_listed.items.is_empty());
    assert_eq!(harvests_by_ids.items, vec![harvest]);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn balances_hide_zero_and_removed_unless_asked(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let fuel = saved_product(&pool, diesel(company_id)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company_id)).await;
    for (product_id, owner_id, harvest_id, quantity) in [
        (grain.id(), None, None, 1_000_i64),
        (grain.id(), Some(Uuid::now_v7()), None, 0),
        (grain.id(), None, Some(harvest.id()), 500),
        (fuel.id(), None, None, 300),
    ] {
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
             VALUES ($1, $2, $3, $4, $5, 0)",
        )
        .bind(company_id)
        .bind(product_id)
        .bind(owner_id)
        .bind(harvest_id)
        .bind(quantity)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query("UPDATE inventory.harvests SET deleted_at = now() WHERE id = $1")
        .bind(harvest.id())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE id = $1")
        .bind(fuel.id())
        .execute(&pool)
        .await
        .unwrap();
    let repository = PgStockBalanceRepository::new(pool.clone());
    let page = PageRequest::new(None, None).unwrap();

    let shown = repository
        .list(company_id, &StockBalanceFilter::default(), &page)
        .await
        .unwrap();
    let all = repository
        .list(
            company_id,
            &StockBalanceFilter {
                include_hidden: true,
                ..StockBalanceFilter::default()
            },
            &page,
        )
        .await
        .unwrap();

    assert_eq!(shown.total, 1);
    assert_eq!(shown.items[0].quantity, 1_000);
    assert_eq!(all.total, 4);
}
