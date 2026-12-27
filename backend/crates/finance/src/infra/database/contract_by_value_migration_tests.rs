use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::testing::{migrate, reapply_after, revert_after};

const BEFORE: &str = "20270105110000";
const UP: &str = include_str!("../../../migrations/20270105120000_add_contracts_by_value.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20270105120000_add_contracts_by_value.down.sql");

const BY_QUANTITY: [&str; 4] = [
    "'purchase', 60000, NULL, 'fixed', 12000, NULL",
    "'purchase', 60000, NULL, 'to_be_fixed', NULL, 0",
    "'sale', 60000, NULL, 'fixed', 12000, NULL",
    "'sale', 60000, NULL, 'to_be_fixed', NULL, NULL",
];

const BY_VALUE: [&str; 4] = [
    "'purchase', NULL, 10000000, 'fixed', 12000, NULL",
    "'purchase', NULL, 10000000, 'to_be_fixed', NULL, 100",
    "'sale', NULL, 10000000, 'fixed', 12000, NULL",
    "'sale', NULL, 10000000, 'board_price', NULL, 0",
];

async fn insert(pool: &PgPool, columns: &str, terms: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(AssertSqlSafe(format!(
        "INSERT INTO finance.contracts
           (id, company_id, partner_id, product_id, harvest_id, payment_modality, delivery_from,
            delivery_until, created_at, {columns})
         VALUES (gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), gen_random_uuid(),
                 gen_random_uuid(), 'on_delivery', '2026-01-01', '2026-06-30', now(), {terms})
         RETURNING id"
    )))
    .fetch_one(pool)
    .await
}

async fn contract(pool: &PgPool, terms: &str) -> Result<Uuid, sqlx::Error> {
    insert(
        pool,
        "kind, quantity, agreed_value, pricing, price_per_sack, premium",
        terms,
    )
    .await
}

async fn rows(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT jsonb_strip_nulls(to_jsonb(c))::text || c.xmin::text
         FROM finance.contracts c ORDER BY c.id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn checks(pool: &PgPool) -> Vec<(String, String, bool)> {
    sqlx::query_as(
        "SELECT conname::text, pg_get_constraintdef(oid), convalidated FROM pg_constraint
         WHERE conrelid = 'finance.contracts'::regclass AND contype = 'c'
           AND conname NOT LIKE 'contracts_shortfall%' ORDER BY conname",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn quantity_is_required(pool: &PgPool) -> bool {
    sqlx::query_scalar(
        "SELECT attnotnull FROM pg_attribute
         WHERE attrelid = 'finance.contracts'::regclass AND attname = 'quantity'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_contracts_that_exist_are_not_rewritten_on_the_way_in_or_back(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE).await;
    let before = checks(&pool).await;
    assert!(quantity_is_required(&pool).await);
    for terms in BY_QUANTITY {
        insert(
            &pool,
            "kind, quantity, pricing, price_per_sack, premium",
            &terms.replacen("NULL, ", "", 1),
        )
        .await
        .unwrap();
    }
    let stored = rows(&pool).await;
    assert_eq!(stored.len(), BY_QUANTITY.len());

    reapply_after(&pool, BEFORE).await;

    assert_eq!(rows(&pool).await, stored);
    assert!(!quantity_is_required(&pool).await);
    let after = checks(&pool).await;
    assert_eq!(after.len(), before.len() + 3);
    assert!(after.iter().all(|(_, _, validated)| *validated));

    revert_after(&pool, BEFORE).await;

    assert_eq!(rows(&pool).await, stored);
    assert_eq!(checks(&pool).await, before);
    assert!(quantity_is_required(&pool).await);
}

#[sqlx::test(migrations = false)]
async fn the_table_takes_a_quantity_or_a_value_and_the_board_price_only_in_a_sale_by_value(
    pool: PgPool,
) {
    migrate(&pool).await;

    for terms in BY_QUANTITY.iter().chain(&BY_VALUE) {
        assert!(contract(&pool, terms).await.is_ok(), "{terms}");
    }
    for (terms, constraint) in [
        (
            "'sale', NULL, NULL, 'fixed', 12000, NULL",
            "contracts_quantity_or_value_check",
        ),
        (
            "'sale', 60000, 10000000, 'fixed', 12000, NULL",
            "contracts_quantity_or_value_check",
        ),
        (
            "'sale', NULL, 0, 'fixed', 12000, NULL",
            "contracts_agreed_value_check",
        ),
        (
            "'sale', 60000, NULL, 'board_price', NULL, 0",
            "contracts_board_price_check",
        ),
        (
            "'purchase', NULL, 10000000, 'board_price', NULL, NULL",
            "contracts_board_price_check",
        ),
        (
            "'sale', NULL, 10000000, 'board_price', NULL, NULL",
            "contracts_premium_pricing_check",
        ),
        (
            "'sale', NULL, 10000000, 'fixed', 12000, 100",
            "contracts_premium_pricing_check",
        ),
        (
            "'sale', NULL, 10000000, 'board_price', 12000, 0",
            "contracts_price_check",
        ),
    ] {
        let refused = contract(&pool, terms).await.unwrap_err();
        assert_eq!(
            refused
                .as_database_error()
                .and_then(|error| error.constraint()),
            Some(constraint),
            "{terms}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn going_back_is_refused_while_a_contract_without_a_quantity_exists(pool: PgPool) {
    migrate(&pool).await;

    for terms in BY_VALUE {
        let id = contract(&pool, terms).await.unwrap();
        let refused = sqlx::raw_sql(DOWN).execute(&pool).await.unwrap_err();
        assert!(
            refused.to_string().contains("does not go back"),
            "{refused}"
        );
        let kept: Option<i64> =
            sqlx::query_scalar("SELECT agreed_value FROM finance.contracts WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(kept, Some(10_000_000));
        sqlx::query("DELETE FROM finance.contracts WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    assert!(quantity_is_required(&pool).await);
}

#[sqlx::test(migrations = false)]
async fn a_check_in_an_unknown_shape_stops_the_migration(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE).await;
    sqlx::raw_sql(
        "ALTER TABLE finance.contracts DROP CONSTRAINT contracts_pricing_check,
           ADD CONSTRAINT contracts_pricing_check
             CHECK (pricing IN ('fixed', 'to_be_fixed', 'other'))",
    )
    .execute(&pool)
    .await
    .unwrap();

    let refused = sqlx::raw_sql(UP).execute(&pool).await.unwrap_err();

    assert!(
        refused.to_string().contains("not in a known shape"),
        "{refused}"
    );
    assert!(quantity_is_required(&pool).await);
}
