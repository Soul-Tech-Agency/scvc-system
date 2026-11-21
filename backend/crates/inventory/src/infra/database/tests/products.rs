use chrono::Utc;
use shared_kernel::events::{EventEnvelope, ProductPurged};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Caller, DomainError, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::{action, outbox_types, registered, saved_product, single};
use crate::application::repositories::{ProductFilter, ProductRepository};
use crate::enterprise::entities::product::tests::{diesel, soybean};
use crate::infra::database::PgProductRepository;

fn rule(result: Result<(), UseCaseError>) -> Option<&'static str> {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => Some(code),
        _ => None,
    }
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn registers_finds_and_searches_products(pool: PgPool) {
    let repository = PgProductRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let product = saved_product(&pool, diesel(company_id)).await;
    saved_product(&pool, soybean(company_id)).await;
    saved_product(&pool, soybean(Uuid::now_v7())).await;

    let found = repository
        .find_by_id(company_id, product.id())
        .await
        .unwrap();
    let page = PageRequest::new(None, None).unwrap();
    let search = repository
        .list(
            company_id,
            &ProductFilter {
                search: Some("diesel".into()),
                ..ProductFilter::default()
            },
            &page,
        )
        .await
        .unwrap();
    let grain = repository
        .list(
            company_id,
            &ProductFilter {
                category: Some("grain".into()),
                subcategory: Some("soybean".into()),
                ..ProductFilter::default()
            },
            &page,
        )
        .await
        .unwrap();

    assert_eq!(found, Some(product.clone()));
    assert!(
        repository
            .find_by_id(Uuid::now_v7(), product.id())
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(search.items, vec![product]);
    assert_eq!(grain.total, 1);
    assert_eq!(outbox_types(&pool).await.len(), 3);
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_name_is_unique_among_products_not_removed(pool: PgPool) {
    let repository = PgProductRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let mut first = saved_product(&pool, diesel(company_id)).await;

    let duplicate = diesel(company_id);
    let conflict = repository
        .register(&duplicate, &action(duplicate.id()))
        .await;
    first.remove(Utc::now());
    repository
        .remove(&first, &action(first.id()))
        .await
        .unwrap();
    let after_removal = repository
        .register(&duplicate, &action(duplicate.id()))
        .await;

    assert!(
        matches!(conflict, Err(RepositoryError::Conflict(name)) if name == "products_company_name_key")
    );
    assert!(after_removal.is_ok());
    assert!(
        repository
            .exists_name(company_id, "Diesel S10", None)
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn remove_is_blocked_by_stock_and_purge_by_any_movement(pool: PgPool) {
    let repository = PgProductRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let mut product = saved_product(&pool, diesel(company_id)).await;
    registered(
        &pool,
        single(
            MovementKind::Entry,
            company_id,
            product.id(),
            None,
            None,
            5,
            50,
        ),
    )
    .await;
    product.remove(Utc::now());

    let removed = repository.remove(&product, &action(product.id())).await;
    let purged = repository.purge(&product, &action(product.id()), &[]).await;

    assert_eq!(rule(removed), Some("product_has_stock"));
    assert_eq!(rule(purged), Some("product_in_use"));
    assert!(
        repository
            .find_by_id(company_id, product.id())
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn purge_deletes_the_product_and_publishes_product_purged(pool: PgPool) {
    let repository = PgProductRepository::new(pool.clone());
    let company_id = Uuid::now_v7();
    let product = saved_product(&pool, diesel(company_id)).await;
    let event = EventEnvelope::new(
        &Caller::system(None),
        &ProductPurged {
            product_id: product.id(),
            company_id,
        },
    );

    repository
        .purge(&product, &action(product.id()), &[event])
        .await
        .unwrap();

    assert!(
        repository
            .find_including_removed(company_id, product.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        outbox_types(&pool)
            .await
            .contains(&"ProductPurged".to_string())
    );
}

#[sqlx::test(migrator = "crate::MIGRATOR", fixtures("outbox"))]
#[ignore = "needs the local Postgres (DATABASE_URL)"]
async fn the_database_rejects_an_invalid_category_pair_or_unit(pool: PgPool) {
    let insert = |category: &'static str, subcategory: Option<&'static str>, unit: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO inventory.products (id, company_id, name, normalized_name, category, subcategory, unit, created_at) \
                 VALUES ($1, $2, 'x', 'x', $3, $4, $5, now())",
            )
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .bind(category)
            .bind(subcategory)
            .bind(unit)
            .execute(&pool)
            .await
        }
    };

    assert!(insert("grain", None, "kilogram").await.is_err());
    assert!(insert("grain", Some("urea"), "kilogram").await.is_err());
    assert!(insert("grain", Some("corn"), "liter").await.is_err());
    assert!(
        insert("fuel", Some("diesel_s10"), "kilogram")
            .await
            .is_err()
    );
    assert!(insert("other", Some("other"), "unit").await.is_err());
    assert!(insert("grain", Some("corn"), "kilogram").await.is_ok());
    assert!(insert("other", None, "unit").await.is_ok());
}
