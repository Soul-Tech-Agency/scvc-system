use sqlx::PgPool;
use uuid::Uuid;

use super::testing::migrate;

const CATALOG_UP: &str =
    include_str!("../../../migrations/20261111190000_add_intercompany_payments_catalog.up.sql");
const CATALOG_DOWN: &str =
    include_str!("../../../migrations/20261111190000_add_intercompany_payments_catalog.down.sql");
const VALIDATE_UP: &str =
    include_str!("../../../migrations/20261111200000_validate_intercompany_checks.up.sql");
const VALIDATE_DOWN: &str =
    include_str!("../../../migrations/20261111200000_validate_intercompany_checks.down.sql");

async fn definition(pool: &PgPool, name: &str) -> (String, bool) {
    sqlx::query_as(
        "SELECT pg_get_constraintdef(oid), convalidated FROM pg_constraint WHERE conname = $1",
    )
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn insert_payment(pool: &PgPool, sides: &str) -> Result<(), sqlx::Error> {
    let (expense, settlement, payable, account, account_id, transaction, receivable) = match sides {
        "both" => (true, true, true, true, true, true, true),
        "half expense" => (true, true, false, true, true, true, true),
        "half account" => (true, true, true, true, true, false, true),
        _ => (false, false, false, false, false, false, false),
    };
    let some = |present: bool| present.then(Uuid::now_v7);
    sqlx::query(
        "INSERT INTO finance.intercompany_payments
           (id, link_id, expense_company_id, settlement_id, payable_title_id, account_company_id,
            account_id, transaction_id, receivable_title_id, expense_company_name,
            account_company_name, account_name, description, net_amount, settled_on, created_by,
            created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'B', 'A', 'Cartão', 'Peças', 100,
                 '2026-11-11', $10, now())",
    )
    .bind(Uuid::now_v7())
    .bind(some(expense && account))
    .bind(some(expense))
    .bind(some(settlement))
    .bind(some(payable))
    .bind(some(account))
    .bind(some(account_id))
    .bind(some(transaction))
    .bind(some(receivable))
    .bind(Uuid::now_v7())
    .execute(pool)
    .await
    .map(|_| ())
}

fn constraint(error: &sqlx::Error) -> Option<&str> {
    error
        .as_database_error()
        .and_then(|error| error.constraint())
}

#[sqlx::test(migrations = false)]
async fn every_widened_check_is_validated_and_names_the_new_values(pool: PgPool) {
    migrate(&pool).await;

    for (name, values) in [
        (
            "settlements_kind_check",
            vec![
                "payment",
                "offset",
                "intercompany",
                "intercompany_payment_id",
            ],
        ),
        (
            "transactions_origin_check",
            vec!["transfer", "intercompany"],
        ),
        (
            "titles_origin_check",
            vec![
                "employee_payment",
                "intercompany_receivable",
                "intercompany_payable",
            ],
        ),
        (
            "titles_partner_check",
            vec!["manual", "intercompany_receivable", "intercompany_payable"],
        ),
        (
            "categories_system_key_check",
            vec![
                "withheld_tax",
                "intercompany_receivable",
                "intercompany_payable",
            ],
        ),
        (
            "settlements_intercompany_payment_fkey",
            vec!["intercompany_payments"],
        ),
    ] {
        let (definition, validated) = definition(&pool, name).await;
        assert!(validated, "{name}");
        for value in values {
            assert!(definition.contains(value), "{name}: {definition}");
        }
    }
    let (kinds, _) = definition(&pool, "settlements_kind_check").await;
    assert!(
        kinds.contains("(kind = 'intercompany'::text) AND (account_id IS NULL) AND (offset_id IS NULL) AND (intercompany_payment_id IS NOT NULL))"),
        "interest and discount allowed on intercompany: {kinds}"
    );
    let index: Option<String> = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes WHERE indexname = 'settlements_intercompany_payment_idx'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert!(
        index.is_some_and(|index| index.contains("WHERE (intercompany_payment_id IS NOT NULL)"))
    );
}

#[sqlx::test(migrations = false)]
async fn a_payment_row_keeps_whole_sides_and_at_least_one(pool: PgPool) {
    migrate(&pool).await;

    insert_payment(&pool, "both").await.unwrap();
    for (sides, expected) in [
        ("half expense", "intercompany_payments_expense_side"),
        ("half account", "intercompany_payments_account_side"),
        ("none", "intercompany_payments_one_side"),
    ] {
        let refused = insert_payment(&pool, sides).await.unwrap_err();
        assert_eq!(constraint(&refused), Some(expected), "{sides}");
    }
    let nulled = sqlx::query(
        "UPDATE finance.intercompany_payments
         SET account_company_id = NULL, account_id = NULL, transaction_id = NULL,
             receivable_title_id = NULL, link_id = NULL",
    )
    .execute(&pool)
    .await;
    assert!(nulled.is_ok(), "one statement nulls a side and the link");
    let refused = sqlx::query(
        "UPDATE finance.intercompany_payments
         SET expense_company_id = NULL, settlement_id = NULL, payable_title_id = NULL",
    )
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(constraint(&refused), Some("intercompany_payments_one_side"));
}

#[sqlx::test(migrations = false)]
async fn the_downs_refuse_while_an_intercompany_row_exists_and_round_trip_without(pool: PgPool) {
    migrate(&pool).await;

    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(VALIDATE_DOWN))
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(CATALOG_DOWN))
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(CATALOG_UP))
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(VALIDATE_UP))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    insert_payment(&pool, "both").await.unwrap();
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(CATALOG_DOWN))
        .execute(&pool)
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("inter-company rows exist"), "{refused}");

    sqlx::query("DELETE FROM finance.intercompany_payments")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.categories (id, company_id, name, kind, system_key, created_at)
         VALUES ($1, $2, 'Acerto entre companhias (a pagar)', 'expense', 'intercompany_payable', now())",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(CATALOG_DOWN))
        .execute(&pool)
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("inter-company rows exist"), "{refused}");
}

#[sqlx::test(migrations = false)]
async fn the_catalog_up_refuses_a_missing_check(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(VALIDATE_DOWN))
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(CATALOG_DOWN))
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("ALTER TABLE finance.titles DROP CONSTRAINT titles_partner_check")
        .execute(&mut *tx)
        .await
        .unwrap();

    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(CATALOG_UP))
        .execute(&mut *tx)
        .await
        .unwrap_err()
        .to_string();

    assert!(
        refused.contains("titles_partner_check is missing on finance.titles or not a CHECK"),
        "{refused}"
    );
}
