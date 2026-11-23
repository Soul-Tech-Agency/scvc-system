use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::{saved_harvest, saved_product};
use crate::application::repositories::{StockBalanceFilter, StockBalanceRepository, StockTotals};
use crate::enterprise::entities::harvest::tests::soybean_2025;
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::enterprise::entities::{Harvest, Product};
use crate::enterprise::value_objects::{Crop, MeasurementUnit, ProductCategory};
use crate::infra::database::PgStockBalanceRepository;
use shared_kernel::PageRequest;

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

fn grain(company_id: Uuid, name: &str, crop: Crop) -> Product {
    Product::new(
        company_id,
        name,
        ProductCategory::Grain(crop),
        MeasurementUnit::Kilogram,
    )
    .unwrap()
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_the_summary_keeps_zero_products_and_nets_own_and_partner_negatives(pool: PgPool) {
    let company = Uuid::now_v7();
    let soy = saved_product(&pool, soybean(company)).await;
    let corn = saved_product(&pool, grain(company, "Milho", Crop::Corn)).await;
    let rice = saved_product(&pool, grain(company, "Arroz", Crop::Corn)).await;
    let wheat = saved_product(&pool, grain(company, "Trigo", Crop::Corn)).await;
    let fuel = saved_product(&pool, diesel(company)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company)).await;
    let (producer, other_producer) = (Uuid::now_v7(), Uuid::now_v7());
    balance(&pool, company, corn.id(), None, None, 0, 0).await;
    balance(&pool, company, corn.id(), Some(producer), None, 0, 0).await;
    balance(&pool, company, rice.id(), None, None, -7_000, 0).await;
    balance(&pool, company, wheat.id(), Some(producer), None, 20_000, 0).await;
    balance(
        &pool,
        company,
        wheat.id(),
        Some(other_producer),
        Some(harvest.id()),
        5_000,
        0,
    )
    .await;
    balance(&pool, company, soy.id(), Some(producer), None, -4_000, 0).await;
    balance(
        &pool,
        company,
        soy.id(),
        Some(producer),
        Some(harvest.id()),
        3_000,
        0,
    )
    .await;
    balance(&pool, company, fuel.id(), None, None, 5_000, 100).await;

    let summary = PgStockBalanceRepository::new(pool.clone())
        .summary(company)
        .await
        .unwrap();

    let rows: Vec<_> = summary
        .iter()
        .map(|p| {
            (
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
            ("Arroz", -7_000, -7_000, 0, 0),
            ("Milho", 0, 0, 0, 0),
            ("Soja", -1_000, 0, -1_000, -4_000),
            ("Trigo", 25_000, 0, 25_000, 0),
        ]
    );
    assert!(summary.iter().all(|p| p.total == p.own + p.partners));
    assert!(summary.iter().all(|p| p.partners_owing <= 0));
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn qa_the_totals_match_the_list_for_every_filter(pool: PgPool) {
    let company = Uuid::now_v7();
    let soy = saved_product(&pool, soybean(company)).await;
    let gone = saved_product(&pool, grain(company, "Milho velho", Crop::Corn)).await;
    let harvest = saved_harvest(&pool, soybean_2025(company)).await;
    let old_harvest = saved_harvest(
        &pool,
        Harvest::new(
            company,
            "Soja 2024/25",
            Crop::Soybean,
            NaiveDate::from_ymd_opt(2024, 9, 1).unwrap(),
            NaiveDate::from_ymd_opt(2025, 4, 30).unwrap(),
        )
        .unwrap(),
    )
    .await;
    sqlx::query("UPDATE inventory.harvests SET deleted_at = now() WHERE id = $1")
        .bind(old_harvest.id())
        .execute(&pool)
        .await
        .unwrap();
    let (producer, debtor) = (Uuid::now_v7(), Uuid::now_v7());
    balance(&pool, company, soy.id(), None, None, 100_000, 250_000).await;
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
        90_000,
    )
    .await;
    balance(&pool, company, soy.id(), Some(debtor), None, -12_000, 0).await;
    balance(
        &pool,
        company,
        soy.id(),
        Some(debtor),
        Some(harvest.id()),
        0,
        0,
    )
    .await;
    balance(
        &pool,
        company,
        soy.id(),
        Some(producer),
        Some(old_harvest.id()),
        8_000,
        16_000,
    )
    .await;
    balance(&pool, company, gone.id(), None, None, 30_000, 60_000).await;
    let foreign = saved_product(&pool, soybean(Uuid::now_v7())).await;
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
    sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE id = $1")
        .bind(gone.id())
        .execute(&pool)
        .await
        .unwrap();
    let repository = PgStockBalanceRepository::new(pool.clone());
    let page = PageRequest::new(Some(1), Some(100)).unwrap();

    let mut filters = Vec::new();
    for product_id in [soy.id(), gone.id()] {
        for owner_id in [None, Some(producer), Some(debtor)] {
            for harvest_id in [None, Some(harvest.id()), Some(old_harvest.id())] {
                for (own_stock, include_hidden, negative) in [
                    (false, false, false),
                    (false, true, false),
                    (false, false, true),
                    (false, true, true),
                    (true, false, false),
                    (true, true, false),
                ] {
                    if own_stock && owner_id.is_some() {
                        continue;
                    }
                    filters.push(StockBalanceFilter {
                        product_id: Some(product_id),
                        owner_id,
                        harvest_id,
                        own_stock,
                        include_hidden,
                        negative,
                        ..StockBalanceFilter::default()
                    });
                }
            }
        }
    }
    for filter in &filters {
        let listed = repository.list(company, filter, &page).await.unwrap();
        let expected = StockTotals {
            quantity: listed.items.iter().map(|b| b.quantity).sum(),
            value: listed.items.iter().map(|b| b.value).sum(),
            count: listed.total,
        };
        let totals = repository.totals(company, filter).await.unwrap();
        assert_eq!(totals, expected, "{filter:?}");
    }

    let of = |product_id| StockBalanceFilter {
        product_id: Some(product_id),
        ..StockBalanceFilter::default()
    };
    assert_eq!(
        repository.totals(company, &of(soy.id())).await.unwrap(),
        StockTotals {
            quantity: 123_000,
            value: 340_000,
            count: 4
        }
    );
    assert_eq!(
        repository
            .totals(
                company,
                &StockBalanceFilter {
                    include_hidden: true,
                    ..of(soy.id())
                }
            )
            .await
            .unwrap(),
        StockTotals {
            quantity: 131_000,
            value: 356_000,
            count: 6
        }
    );
    assert_eq!(
        repository.totals(company, &of(gone.id())).await.unwrap(),
        StockTotals::default()
    );
}
