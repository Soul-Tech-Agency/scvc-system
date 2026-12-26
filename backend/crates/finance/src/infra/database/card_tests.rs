use sqlx::PgPool;
use uuid::Uuid;

use super::testing::{migrate, reapply_after, revert_after};

const VERSION: &str = "20261224100000";
const UP: &str = include_str!("../../../migrations/20261224100000_add_cards.up.sql");
const DOWN: &str = include_str!("../../../migrations/20261224100000_add_cards.down.sql");

async fn account(pool: &PgPool, company_id: Uuid, name: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($1, $2, $3, 'bank', 0, '2026-01-01', now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(name)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn card(pool: &PgPool, company_id: Uuid, account_id: Uuid) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.cards
           (id, company_id, kind, name, brand, last_digits, bank_account_id, created_at)
         VALUES ($1, $2, 'debit', 'Cartão', 'Bandeira', '0000', $3, now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(account_id)
    .execute(pool)
    .await?;
    Ok(id)
}

#[sqlx::test(migrations = false)]
async fn the_migration_goes_down_and_up_without_cards_and_refuses_with_them(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, VERSION).await;
    sqlx::raw_sql(DOWN).execute(&pool).await.unwrap();
    sqlx::raw_sql(UP).execute(&pool).await.unwrap();
    reapply_after(&pool, VERSION).await;
    let company = Uuid::now_v7();
    let bank = account(&pool, company, "Banco").await;
    card(&pool, company, bank).await.unwrap();
    revert_after(&pool, VERSION).await;

    assert!(sqlx::raw_sql(DOWN).execute(&pool).await.is_err());
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.cards")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 1);
}

#[sqlx::test(migrations = false)]
async fn the_tables_refuse_an_account_a_card_or_a_transaction_of_another_company(pool: PgPool) {
    migrate(&pool).await;
    let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
    let bank = account(&pool, company, "Banco").await;
    let second = account(&pool, company, "Outro banco").await;
    let foreign = account(&pool, other, "Banco").await;
    let own = card(&pool, company, bank).await.unwrap();
    let theirs = card(&pool, other, foreign).await.unwrap();
    let transaction = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, created_at)
         VALUES ($1, $2, $3, 'out', 1, '2026-01-10', 'x', 'settlement', $4, now())",
    )
    .bind(transaction)
    .bind(company)
    .bind(bank)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    let mark = async |company_id: Uuid, card_id: Uuid, account_id: Uuid| {
        sqlx::query(
            "INSERT INTO finance.transaction_cards (transaction_id, company_id, card_id, account_id)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(transaction)
        .bind(company_id)
        .bind(card_id)
        .bind(account_id)
        .execute(&pool)
        .await
        .is_ok()
    };

    assert!(card(&pool, company, foreign).await.is_err());
    assert!(!mark(company, own, second).await);
    assert!(!mark(company, theirs, bank).await);
    assert!(!mark(other, theirs, bank).await);
    assert!(mark(company, own, bank).await);
}
