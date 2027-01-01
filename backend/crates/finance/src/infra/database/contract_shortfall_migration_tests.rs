use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::repositories;
use super::testing::{migrate, reapply_after, revert_after};
use crate::enterprise::value_objects::contract_shortfall::{ContractShortfall, ShortfallDebtor};
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const BEFORE: &str = "20270106999999";
const UP: &str =
    include_str!("../../../migrations/20270107120000_add_contract_shortfall_charges.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20270107120000_add_contract_shortfall_charges.down.sql");

const CLOSED: &str = "'2026-12-28T12:00:00Z'";
const COMPLETE: &str = "'partner', 18000000, 11000, 12500, 450000, 400000";
const TYPED: &str = "'company', 18000000, NULL, NULL, NULL, 400000";
const NOTHING: &str = "NULL, NULL, NULL, NULL, NULL, NULL";

async fn run(pool: &PgPool, sql: &str) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(pool)
        .await
        .map(|_| ())
}

/// What a later release will write, as SQL: this one has no code that charges.
async fn contract(
    pool: &PgPool,
    company: Uuid,
    kind: &str,
    closed_at: &str,
    shortfall: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(AssertSqlSafe(format!(
        "INSERT INTO finance.contracts
           (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
            price_per_sack, payment_modality, delivery_from, delivery_until, created_at, closed_at,
            shortfall_owed_by, shortfall_quantity, shortfall_contract_price,
            shortfall_board_price, shortfall_suggested_amount, shortfall_amount)
         VALUES (gen_random_uuid(), '{company}', '{kind}', gen_random_uuid(), gen_random_uuid(),
                 gen_random_uuid(), 60000000, 'fixed', 11000, 'on_delivery', '2026-01-01',
                 '2026-06-30', now(), {closed_at}, {shortfall})
         RETURNING id"
    )))
    .fetch_one(pool)
    .await
}

async fn category(pool: &PgPool, company: Uuid, key: &str) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(AssertSqlSafe(format!(
        "INSERT INTO finance.categories (id, company_id, name, kind, system_key, created_at)
         VALUES (gen_random_uuid(), '{company}', gen_random_uuid()::text, 'income', {key}, now())
         RETURNING id"
    )))
    .fetch_one(pool)
    .await
}

async fn title(
    pool: &PgPool,
    company: Uuid,
    category: Uuid,
    origin: &str,
) -> Result<Uuid, sqlx::Error> {
    let title = Uuid::now_v7();
    run(
        pool,
        &format!(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at)
             VALUES ('{title}', '{company}', 'receivable', gen_random_uuid(), 'Diferença Exemplo',
                     '{category}', {origin}, now());
             INSERT INTO finance.installments
               (title_id, company_id, number, due_on, amount, settled)
             VALUES ('{title}', '{company}', 1, '2026-12-28', 400000, 0)"
        ),
    )
    .await?;
    Ok(title)
}

fn constraint_of(error: &sqlx::Error) -> Option<&str> {
    error
        .as_database_error()
        .and_then(|error| error.constraint())
}

async fn checks(pool: &PgPool) -> Vec<(String, String, bool)> {
    sqlx::query_as(
        "SELECT conname::text, pg_get_constraintdef(oid), convalidated FROM pg_constraint
         WHERE contype = 'c'
           AND conrelid IN ('finance.contracts'::regclass, 'finance.titles'::regclass,
                            'finance.categories'::regclass)
         ORDER BY conname",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn rows(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT jsonb_strip_nulls(to_jsonb(c))::text || c.xmin::text FROM finance.contracts c
         UNION ALL SELECT jsonb_strip_nulls(to_jsonb(t) - 'origin_seq')::text || t.xmin::text
         FROM finance.titles t
         UNION ALL SELECT to_jsonb(k)::text || k.xmin::text FROM finance.categories k
         ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_charge_its_contract_and_its_category_are_read(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let repositories = repositories(&pool);
    let charged = contract(&pool, company, "purchase", CLOSED, COMPLETE)
        .await
        .unwrap();
    let typed = contract(&pool, company, "sale", CLOSED, TYPED)
        .await
        .unwrap();
    let plain = contract(&pool, company, "purchase", CLOSED, NOTHING)
        .await
        .unwrap();
    let category_id = category(&pool, company, "'contract_shortfall_receivable'")
        .await
        .unwrap();
    let origin = format!("'contract_shortfall', '{charged}'");
    let title_id = title(&pool, company, category_id, &origin).await.unwrap();

    let mut read = Vec::new();
    for id in [charged, typed, plain] {
        let contract = repositories.contracts.find(company, id).await.unwrap();
        read.push(contract.unwrap().shortfall());
    }
    let titles = repositories
        .titles
        .by_origins(company, &[TitleOrigin::ContractShortfall(charged)])
        .await
        .unwrap();
    let categories = repositories
        .categories
        .find_many(company, &[category_id])
        .await
        .unwrap();

    let complete = ContractShortfall {
        owed_by: ShortfallDebtor::Partner,
        quantity: 18_000_000,
        contract_price: Some(11_000),
        board_price: Some(12_500),
        suggested_amount: Some(450_000),
        amount: 400_000,
    };
    let by_hand = ContractShortfall {
        owed_by: ShortfallDebtor::Company,
        contract_price: None,
        board_price: None,
        suggested_amount: None,
        ..complete
    };
    assert_eq!(read, [Some(complete), Some(by_hand), None]);
    assert_eq!(titles.len(), 1);
    assert_eq!(titles[0].id(), title_id);
    assert_eq!(titles[0].amount(), 400_000);
    assert_eq!(
        categories[0].system_key(),
        Some(SystemCategory::ContractShortfallReceivable)
    );
    let second = title(&pool, company, category_id, &origin)
        .await
        .unwrap_err();
    assert!(matches!(
        constraint_of(&second),
        Some("titles_origin_live_key" | "titles_origin_seq_key")
    ));
}

#[sqlx::test(migrations = false)]
async fn the_table_takes_only_a_whole_charge_of_a_closed_contract(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();

    for (kind, closed_at, shortfall, constraint) in [
        ("purchase", "NULL", COMPLETE, "contracts_shortfall_check"),
        (
            "purchase",
            CLOSED,
            TYPED,
            "contracts_shortfall_owed_by_check",
        ),
        (
            "sale",
            CLOSED,
            "'other', 18000000, NULL, NULL, NULL, 400000",
            "contracts_shortfall_owed_by_check",
        ),
        (
            "sale",
            CLOSED,
            "NULL, 18000000, NULL, NULL, NULL, 400000",
            "contracts_shortfall_check",
        ),
        (
            "sale",
            CLOSED,
            "NULL, NULL, NULL, 12500, NULL, NULL",
            "contracts_shortfall_check",
        ),
        (
            "sale",
            CLOSED,
            "'partner', 18000000, 11000, NULL, 450000, 400000",
            "contracts_shortfall_check",
        ),
        (
            "sale",
            CLOSED,
            "'partner', 18000000, NULL, NULL, NULL, 0",
            "contracts_shortfall_positive_check",
        ),
    ] {
        let refused = contract(&pool, company, kind, closed_at, shortfall)
            .await
            .unwrap_err();
        assert_eq!(constraint_of(&refused), Some(constraint), "{shortfall}");
    }
}

#[sqlx::test(migrations = false)]
async fn what_exists_is_not_rewritten_and_the_checks_only_gain_the_new_values(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    contract(&pool, company, "purchase", CLOSED, NOTHING)
        .await
        .unwrap();
    contract(&pool, company, "sale", "NULL", NOTHING)
        .await
        .unwrap();
    let category_id = category(&pool, company, "'grain_sale'").await.unwrap();
    title(&pool, company, category_id, "'manual', NULL")
        .await
        .unwrap();
    let stored = rows(&pool).await;
    let after = checks(&pool).await;
    assert!(after.iter().all(|(_, _, validated)| *validated));

    revert_after(&pool, BEFORE).await;

    let expected: Vec<_> = after
        .iter()
        .filter(|(name, ..)| !name.starts_with("contracts_shortfall"))
        .map(|(name, definition, validated)| {
            let definition = definition
                .replace(", 'contract_shortfall'::text", "")
                .replace(", 'sale_allocation'::text", "")
                .replace(", 'broker_debit'::text", "")
                .replace(", 'contract_shortfall_receivable'::text", "")
                .replace(", 'contract_shortfall_payable'::text", "");
            (name.clone(), definition, *validated)
        })
        .collect();
    assert_eq!(after.len(), expected.len() + 3);
    assert_eq!(checks(&pool).await, expected);
    assert_eq!(rows(&pool).await, stored);

    reapply_after(&pool, BEFORE).await;

    assert_eq!(checks(&pool).await, after);
    assert_eq!(rows(&pool).await, stored);
}

#[sqlx::test(migrations = false)]
async fn going_back_is_refused_while_any_part_of_a_charge_exists(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let refused = || async {
        let error = run(&pool, DOWN).await.unwrap_err().to_string();
        assert!(error.contains("does not go back"), "{error}");
    };

    contract(&pool, company, "purchase", CLOSED, COMPLETE)
        .await
        .unwrap();
    refused().await;
    run(&pool, "DELETE FROM finance.contracts").await.unwrap();

    category(&pool, company, "'contract_shortfall_payable'")
        .await
        .unwrap();
    refused().await;
    run(&pool, "DELETE FROM finance.categories").await.unwrap();

    let category_id = category(&pool, company, "NULL").await.unwrap();
    title(
        &pool,
        company,
        category_id,
        "'contract_shortfall', gen_random_uuid()",
    )
    .await
    .unwrap();
    refused().await;
}

#[sqlx::test(migrations = false)]
async fn a_check_in_an_unknown_shape_stops_the_migration(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE).await;
    for (table, name, column) in [
        ("finance.titles", "titles_origin_check", "origin"),
        (
            "finance.categories",
            "categories_system_key_check",
            "system_key",
        ),
    ] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(AssertSqlSafe(format!(
            "ALTER TABLE {table} DROP CONSTRAINT {name};
             ALTER TABLE {table} ADD CONSTRAINT {name} CHECK ({column} IN ('manual', 'gift'))"
        )))
        .execute(&mut *tx)
        .await
        .unwrap();

        let refused = sqlx::raw_sql(UP).execute(&mut *tx).await.unwrap_err();

        assert!(
            refused
                .to_string()
                .contains(&format!("{name} is not in a known shape")),
            "{refused}"
        );
    }
}
