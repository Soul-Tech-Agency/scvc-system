use sqlx::PgPool;
use uuid::Uuid;

use super::testing::{migrate, revert_latest};

const UP: &str = include_str!("../../../migrations/20261111170000_allow_card_accounts.up.sql");
const DOWN: &str = include_str!("../../../migrations/20261111170000_allow_card_accounts.down.sql");

async fn insert(pool: &PgPool, kind: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO finance.accounts (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($1, $2, $3, $4, 0, '2026-01-01', now())",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .bind(format!("Conta {kind}"))
    .bind(kind)
    .execute(pool)
    .await
    .map(|_| ())
}

#[sqlx::test(migrations = false)]
async fn the_check_is_named_and_takes_the_three_kinds_only(pool: PgPool) {
    migrate(&pool).await;

    for kind in ["bank", "cash", "card"] {
        insert(&pool, kind).await.unwrap();
    }
    let refused = insert(&pool, "voucher").await.unwrap_err();
    let constraint: Option<String> = sqlx::query_scalar(
        "SELECT conname::text FROM pg_constraint
         WHERE conrelid = 'finance.accounts'::regclass AND conname = 'accounts_kind_check'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();

    assert_eq!(
        refused
            .as_database_error()
            .and_then(|error| error.constraint()),
        Some("accounts_kind_check")
    );
    assert_eq!(constraint.as_deref(), Some("accounts_kind_check"));
    let definition: String = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint
         WHERE conrelid = 'finance.accounts'::regclass AND conname = 'accounts_kind_check'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(definition.contains("card"), "{definition}");
}

#[sqlx::test(migrations = false)]
async fn the_down_migration_refuses_while_a_card_exists_even_a_removed_one(pool: PgPool) {
    migrate(&pool).await;
    revert_latest(&pool).await;
    insert(&pool, "card").await.unwrap();
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE kind = 'card'")
        .execute(&pool)
        .await
        .unwrap();

    let mut tx = pool.begin().await.unwrap();
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(DOWN))
        .execute(&mut *tx)
        .await;

    let message = refused.unwrap_err().to_string();
    assert!(message.contains("card accounts exist"), "{message}");
}

#[sqlx::test(migrations = false)]
async fn the_up_migration_refuses_a_missing_check(pool: PgPool) {
    migrate(&pool).await;
    sqlx::query("ALTER TABLE finance.accounts DROP CONSTRAINT accounts_kind_check")
        .execute(&pool)
        .await
        .unwrap();

    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(UP))
        .execute(&pool)
        .await
        .unwrap_err()
        .to_string();

    assert!(
        refused.contains("finance.accounts_kind_check is missing or not a CHECK"),
        "{refused}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_up_migration_refuses_a_constraint_that_is_not_a_check(pool: PgPool) {
    migrate(&pool).await;
    sqlx::query("ALTER TABLE finance.accounts DROP CONSTRAINT accounts_kind_check")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "ALTER TABLE finance.accounts ADD CONSTRAINT accounts_kind_check UNIQUE (id, kind)",
    )
    .execute(&pool)
    .await
    .unwrap();

    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(UP))
        .execute(&pool)
        .await
        .unwrap_err()
        .to_string();

    assert!(refused.contains("is missing or not a CHECK"), "{refused}");
}

#[sqlx::test(migrations = false)]
async fn the_down_migration_refuses_a_missing_check(pool: PgPool) {
    migrate(&pool).await;
    revert_latest(&pool).await;
    sqlx::query("ALTER TABLE finance.accounts DROP CONSTRAINT accounts_kind_check")
        .execute(&pool)
        .await
        .unwrap();

    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(DOWN))
        .execute(&pool)
        .await
        .unwrap_err()
        .to_string();

    assert!(refused.contains("is missing or not a CHECK"), "{refused}");
}

#[sqlx::test(migrations = false)]
async fn the_down_migration_restores_the_two_value_check_when_no_card_exists(pool: PgPool) {
    migrate(&pool).await;
    revert_latest(&pool).await;
    insert(&pool, "bank").await.unwrap();

    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(DOWN))
        .execute(&mut *tx)
        .await
        .unwrap();
    let card = sqlx::query(
        "INSERT INTO finance.accounts (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($1, $2, 'Cartão', 'card', 0, '2026-01-01', now())",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&mut *tx)
    .await;

    assert_eq!(
        card.unwrap_err()
            .as_database_error()
            .and_then(|error| error.constraint()),
        Some("accounts_kind_check")
    );
}
