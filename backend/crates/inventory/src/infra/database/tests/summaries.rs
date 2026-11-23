use sqlx::PgPool;
use uuid::Uuid;

use super::{saved_harvest, saved_product};
use crate::application::repositories::{StockBalanceFilter, StockBalanceRepository, StockTotals};
use crate::enterprise::entities::Product;
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::enterprise::value_objects::{Crop, MeasurementUnit, ProductCategory};
use crate::infra::database::PgStockBalanceRepository;

async fn balance(
    pool: &PgPool,
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    value: i64,
) {
    sqlx::query(
        "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, harvest_id, quantity, value) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(company_id)
    .bind(product_id)
    .bind(owner_id)
    .bind(harvest_id)
    .bind(quantity)
    .bind(value)
    .execute(pool)
    .await
    .unwrap();
}

fn grain(company_id: Uuid, name: &str) -> Product {
    Product::new(
        company_id,
        name,
        ProductCategory::Grain(Crop::Corn),
        MeasurementUnit::Kilogram,
    )
    .unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_summary_sums_each_grain_product_of_the_company_with_zero_rows(pool: PgPool) {
    let company = Uuid::now_v7();
    let other = Uuid::now_v7();
    let soy = saved_product(&pool, soybean(company)).await;
    let corn = saved_product(&pool, grain(company, "Milho")).await;
    let diesel = saved_product(&pool, diesel(company)).await;
    let removed = saved_product(&pool, grain(company, "Arroz velho")).await;
    let foreign = saved_product(&pool, soybean(other)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company)).await;
    let (producer, debtor, other_debtor) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    balance(&pool, company, soy.id(), None, None, 100_000, 0).await;
    balance(
        &pool,
        company,
        soy.id(),
        None,
        Some(harvest.id()),
        -10_000,
        0,
    )
    .await;
    balance(
        &pool,
        company,
        soy.id(),
        Some(producer),
        Some(harvest.id()),
        45_000,
        0,
    )
    .await;
    balance(&pool, company, soy.id(), Some(debtor), None, -12_000, 0).await;
    balance(
        &pool,
        company,
        soy.id(),
        Some(other_debtor),
        None,
        -3_000,
        0,
    )
    .await;
    balance(&pool, company, soy.id(), Some(Uuid::now_v7()), None, 0, 0).await;
    balance(&pool, company, diesel.id(), None, None, 5_000, 100).await;
    balance(&pool, other, foreign.id(), None, None, 999, 0).await;
    sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE id = $1")
        .bind(removed.id())
        .execute(&pool)
        .await
        .unwrap();

    let summary = PgStockBalanceRepository::new(pool.clone())
        .summary(company)
        .await
        .unwrap();

    let rows: Vec<_> = summary
        .iter()
        .map(|p| {
            (
                p.product_id,
                p.product_name.as_str(),
                p.total,
                p.own,
                p.partners,
                p.partners_owing,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (corn.id(), "Milho", 0, 0, 0, 0),
            (soy.id(), "Soja", 120_000, 90_000, 30_000, -15_000),
        ]
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_totals_sum_what_the_list_returns_with_the_same_filters(pool: PgPool) {
    let company = Uuid::now_v7();
    let soy = saved_product(&pool, soybean(company)).await;
    let diesel = saved_product(&pool, diesel(company)).await;
    let foreign = saved_product(&pool, soybean(Uuid::now_v7())).await;
    let harvest = saved_harvest(&pool, soybean_2025(company)).await;
    let (producer, debtor) = (Uuid::now_v7(), Uuid::now_v7());
    balance(&pool, company, soy.id(), None, None, 100_000, 0).await;
    balance(
        &pool,
        company,
        soy.id(),
        Some(producer),
        Some(harvest.id()),
        40_000,
        0,
    )
    .await;
    balance(&pool, company, soy.id(), Some(debtor), None, -15_000, 0).await;
    balance(&pool, company, soy.id(), Some(Uuid::now_v7()), None, 0, 0).await;
    balance(
        &pool,
        company,
        diesel.id(),
        None,
        None,
        3_000_000,
        1_830_000,
    )
    .await;
    balance(
        &pool,
        foreign.company_id(),
        foreign.id(),
        None,
        None,
        999,
        0,
    )
    .await;
    let repository = PgStockBalanceRepository::new(pool.clone());
    let totals = |filter: StockBalanceFilter| {
        let repository = &repository;
        async move { repository.totals(company, &filter).await.unwrap() }
    };
    let of = |product_id| StockBalanceFilter {
        product_id: Some(product_id),
        ..StockBalanceFilter::default()
    };
    let sums = |quantity, value, count| StockTotals {
        quantity,
        value,
        count,
    };

    assert_eq!(totals(of(soy.id())).await, sums(125_000, 0, 3));
    assert_eq!(
        totals(StockBalanceFilter {
            include_hidden: true,
            ..of(soy.id())
        })
        .await,
        sums(125_000, 0, 4)
    );
    assert_eq!(
        totals(StockBalanceFilter {
            negative: true,
            ..of(soy.id())
        })
        .await,
        sums(-15_000, 0, 1)
    );
    assert_eq!(
        totals(StockBalanceFilter {
            own_stock: true,
            ..of(soy.id())
        })
        .await,
        sums(100_000, 0, 1)
    );
    assert_eq!(
        totals(StockBalanceFilter {
            harvest_id: Some(harvest.id()),
            ..of(soy.id())
        })
        .await,
        sums(40_000, 0, 1)
    );
    assert_eq!(totals(of(diesel.id())).await, sums(3_000_000, 1_830_000, 1));
    assert_eq!(totals(of(foreign.id())).await, sums(0, 0, 0));
}
