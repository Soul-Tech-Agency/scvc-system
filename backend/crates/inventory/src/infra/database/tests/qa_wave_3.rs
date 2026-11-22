use chrono::Utc;
use shared_kernel::PageRequest;
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, done, refusal, saved_harvest, saved_product};
use crate::application::repositories::{
    HarvestFilter, HarvestRepository, ProductFilter, ProductRepository, Refusal,
    StockBalanceFilter, StockBalanceRepository,
};
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::enterprise::entities::{Harvest, Product};
use crate::enterprise::value_objects::{Crop, normalize_name};
use crate::infra::database::{PgHarvestRepository, PgProductRepository, PgStockBalanceRepository};

fn named(company_id: Uuid, name: &str) -> Product {
    let model = diesel(company_id);
    Product::new(company_id, name, model.category(), model.unit()).unwrap()
}

async fn legacy_twin(pool: &PgPool, of: &Product, name: &str) -> Product {
    let twin = Product::new(of.company_id(), name, of.category(), of.unit()).unwrap();
    sqlx::query(
        "INSERT INTO inventory.products (id, company_id, name, normalized_name, category, subcategory, unit, created_at) \
         SELECT $1, company_id, $2, $3, category, subcategory, unit, now() FROM inventory.products WHERE id = $4",
    )
    .bind(twin.id())
    .bind(name)
    .bind(normalize_name(name))
    .bind(of.id())
    .execute(pool)
    .await
    .unwrap();
    twin
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn two_products_registered_at_once_with_the_same_name_keep_only_one(pool: PgPool) {
    let company_id = Uuid::now_v7();
    for _ in 0..5 {
        let first = named(company_id, "Adubo Foliar");
        let second = named(company_id, "ADUBO  foliár");
        let a = PgProductRepository::new(pool.clone());
        let b = PgProductRepository::new(pool.clone());

        let (first_action, second_action) = (action(first.id()), action(second.id()));

        let (one, two) = tokio::join!(
            a.register(&first, &first_action),
            b.register(&second, &second_action)
        );

        let refused = [refusal(one), refusal(two)];
        assert_eq!(
            refused
                .iter()
                .filter(|r| **r == Some(Refusal::ProductNameInUse))
                .count(),
            1
        );
        let stored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM inventory.products WHERE company_id = $1 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, 1);
        sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE company_id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();
    }
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_removed_or_foreign_name_is_free_and_a_legacy_twin_may_keep_its_name(pool: PgPool) {
    let repository = PgProductRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let mut removed = saved_product(&pool, named(company_id, "Milho Pipoca")).await;
    removed.remove(Utc::now());
    done(repository.remove(&removed, &action(removed.id())).await);
    saved_product(&pool, named(Uuid::now_v7(), "Gasolina")).await;
    let reused = named(company_id, "milho pipoca");
    let foreign = named(company_id, "GASOLINA");
    let mut original = saved_product(&pool, named(company_id, "Óleo Diesel")).await;
    let mut twin = legacy_twin(&pool, &original, "oleo diesel").await;

    let reused_result = repository.register(&reused, &action(reused.id())).await;
    let foreign_result = repository.register(&foreign, &action(foreign.id())).await;
    original.rename("ÓLEO DIESEL").unwrap();
    let same_key = repository.update(&original, &action(original.id())).await;
    twin.rename("Óleo Diesel S10").unwrap();
    let away = repository.update(&twin, &action(twin.id())).await;
    twin.rename("Óleo diesel").unwrap();
    let back = repository.update(&twin, &action(twin.id())).await;

    done(reused_result);
    done(foreign_result);
    done(same_key);
    done(away);
    assert_eq!(refusal(back), Some(Refusal::ProductNameInUse));
    let mut names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM inventory.products WHERE company_id = $1 AND deleted_at IS NULL",
    )
    .bind(company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    names.sort();
    assert_eq!(
        names,
        vec!["GASOLINA", "milho pipoca", "ÓLEO DIESEL", "Óleo Diesel S10"]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn ids_combine_with_the_other_filters_and_stay_in_the_company(pool: PgPool) {
    let products = PgProductRepository::new(pool.clone());
    let harvests = PgHarvestRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let mut fuel = saved_product(&pool, diesel(company_id)).await;
    fuel.remove(Utc::now());
    done(products.remove(&fuel, &action(fuel.id())).await);
    let soy = saved_harvest(&pool, soybean_2025(company_id)).await;
    let mut corn = saved_harvest(
        &pool,
        Harvest::new(
            company_id,
            "Milho 2026",
            Crop::Corn,
            soy.starts_on(),
            soy.ends_on(),
        )
        .unwrap(),
    )
    .await;
    corn.remove(Utc::now());
    done(harvests.remove(&corn, &action(corn.id())).await);
    let stranger = saved_harvest(&pool, soybean_2025(Uuid::now_v7())).await;
    let page = PageRequest::new(None, None).unwrap();
    let ids = Some(vec![grain.id(), fuel.id()]);

    let by_category = products
        .list(
            company_id,
            &ProductFilter {
                ids: ids.clone(),
                category: Some(fuel.category().as_str().to_string()),
                ..ProductFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let by_search = products
        .list(
            company_id,
            &ProductFilter {
                ids,
                search: Some(normalize_name(grain.name())),
                ..ProductFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let by_crop = harvests
        .list(
            company_id,
            &HarvestFilter {
                ids: Some(vec![soy.id(), corn.id(), stranger.id()]),
                crop: Some(Crop::Corn),
                ..HarvestFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let foreign = harvests
        .list(
            company_id,
            &HarvestFilter {
                ids: Some(vec![stranger.id()]),
                ..HarvestFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let none = products
        .list(
            company_id,
            &ProductFilter {
                ids: Some(vec![Uuid::now_v7()]),
                ..ProductFilter::default()
            },
            &page,
        )
        .await
        .unwrap();

    assert_eq!(by_category.items, vec![fuel.clone()]);
    assert!(by_category.items[0].deleted_at().is_some());
    assert_eq!(by_search.items, vec![grain]);
    assert_eq!(by_crop.items, vec![corn]);
    assert_eq!(by_crop.total, 1);
    assert_eq!(foreign.total, 0);
    assert_eq!(none.total, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_partner_balance_is_shown_and_include_hidden_keeps_the_other_filters(pool: PgPool) {
    let company_id = Uuid::now_v7();
    let grain = saved_product(&pool, soybean(company_id)).await;
    let producer = Uuid::now_v7();
    for (owner_id, quantity) in [(None, 0_i64), (Some(producer), 700)] {
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
             VALUES ($1, $2, $3, NULL, $4, 0)",
        )
        .bind(company_id)
        .bind(grain.id())
        .bind(owner_id)
        .bind(quantity)
        .execute(&pool)
        .await
        .unwrap();
    }
    let repository = PgStockBalanceRepository::new(pool.clone());
    let page = PageRequest::new(None, None).unwrap();

    let shown = repository
        .list(company_id, &StockBalanceFilter::default(), &page)
        .await
        .unwrap();
    let own_hidden = repository
        .list(
            company_id,
            &StockBalanceFilter {
                own_stock: true,
                include_hidden: true,
                ..StockBalanceFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let foreign = repository
        .list(
            Uuid::now_v7(),
            &StockBalanceFilter {
                include_hidden: true,
                ..StockBalanceFilter::default()
            },
            &page,
        )
        .await
        .unwrap();

    assert_eq!(shown.total, 1);
    assert_eq!(shown.items[0].quantity, 700);
    assert_eq!(own_hidden.total, 1);
    assert_eq!(own_hidden.items[0].quantity, 0);
    assert_eq!(foreign.total, 0);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn a_legacy_twin_differing_only_in_spaces_keeps_its_name_and_its_stored_value(pool: PgPool) {
    let repository = PgProductRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let original = saved_product(&pool, named(company_id, "Diesel S10")).await;
    let mut twin = legacy_twin(&pool, &original, "Diesel S-10").await;

    twin.rename("DIESEL  S 10").unwrap();
    let respaced = repository.update(&twin, &action(twin.id())).await;
    let mut other = saved_product(&pool, named(company_id, "Gasolina")).await;
    other.rename("dieselS10").unwrap();
    let taken = repository.update(&other, &action(other.id())).await;

    assert_eq!(done(respaced), ());
    assert_eq!(refusal(taken), Some(Refusal::ProductNameInUse));
    let stored: Vec<String> = sqlx::query_scalar(
        "SELECT normalized_name FROM inventory.products WHERE company_id = $1 ORDER BY normalized_name COLLATE \"C\"",
    )
    .bind(company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(stored, vec!["diesel s 10", "diesel s10", "gasolina"]);
}
