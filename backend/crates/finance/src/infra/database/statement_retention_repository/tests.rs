use chrono::NaiveDate;
use shared_kernel::Caller;
use shared_kernel::events::ActionPerformed;
use sqlx::PgPool;
use uuid::Uuid;

use super::*;
use crate::infra::database::testing::migrate;

const MEMO: &str = "PIX RECEBIDO JOAO DA SILVA 123.456.789-00";

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn action(statement: &PurgedStatement) -> ActionPerformed {
    ActionPerformed::new(
        &Caller::system(None),
        "finance.bank_statement.purge",
        "bank_statement",
        statement.id,
    )
}

struct Seeded {
    statement_id: Uuid,
    file_id: Uuid,
}

async fn account(pool: &PgPool, company_id: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($1, $2, 'Sicredi', 'cash', 0, DATE '2019-01-01', now())",
    )
    .bind(id)
    .bind(company_id)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn seed(
    pool: &PgPool,
    company_id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
    retain_until: NaiveDate,
) -> Seeded {
    let file_id = Uuid::now_v7();
    let statement_id = Uuid::now_v7();
    let content = b"OFXHEADER:100".to_vec();
    sqlx::query(
        "INSERT INTO finance.bank_statement_files (id, company_id, content, sha256, size_bytes)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(file_id)
    .bind(company_id)
    .bind(&content)
    .bind(vec![7u8; 32])
    .bind(i32::try_from(content.len()).unwrap())
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.bank_statements
           (id, company_id, account_id, month, format, file_id, period_start, period_end,
            line_count_file, uploaded_by, uploaded_at, retain_until)
         VALUES ($1, $2, $3, $4, 'ofx', $5, $4, ($4 + INTERVAL '1 month' - INTERVAL '1 day')::date,
                 2, $6, now(), $7)",
    )
    .bind(statement_id)
    .bind(company_id)
    .bind(account_id)
    .bind(month)
    .bind(file_id)
    .bind(Uuid::now_v7())
    .bind(retain_until)
    .execute(pool)
    .await
    .unwrap();
    let mut lines = Vec::new();
    for position in 0..2 {
        let line_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.bank_statement_lines
               (id, company_id, statement_id, position, posted_on, amount, fitid, memo)
             VALUES ($1, $2, $3, $4, $5, 1000, $6, $7)",
        )
        .bind(line_id)
        .bind(company_id)
        .bind(statement_id)
        .bind(position)
        .bind(month)
        .bind(format!("FIT{position}"))
        .bind(MEMO)
        .execute(pool)
        .await
        .unwrap();
        lines.push(line_id);
    }
    let match_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.statement_matches
           (id, company_id, statement_id, account_id, month, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, now())",
    )
    .bind(match_id)
    .bind(company_id)
    .bind(statement_id)
    .bind(account_id)
    .bind(month)
    .bind(Uuid::now_v7())
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.statement_match_lines (match_id, line_id, company_id)
         VALUES ($1, $2, $3)",
    )
    .bind(match_id)
    .bind(lines[0])
    .bind(company_id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.statement_match_transactions (match_id, transaction_id, company_id)
         VALUES ($1, $2, $3)",
    )
    .bind(match_id)
    .bind(Uuid::now_v7())
    .bind(company_id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.statement_auto_exclusions
           (statement_id, line_id, transaction_id, company_id, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, now())",
    )
    .bind(statement_id)
    .bind(lines[1])
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(Uuid::now_v7())
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, statement_id, statement_sha256, matched_lines)
         VALUES ($1, $2, $3, $4, $5, now(), 2000, 2000, 'ledger', $6, $7, 2)",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(account_id)
    .bind(month)
    .bind(Uuid::now_v7())
    .bind(statement_id)
    .bind(vec![7u8; 32])
    .execute(pool)
    .await
    .unwrap();
    Seeded {
        statement_id,
        file_id,
    }
}

async fn count(pool: &PgPool, sql: &'static str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn remains(pool: &PgPool, seeded: &Seeded) -> [i64; 7] {
    [
        count(
            pool,
            "SELECT count(*) FROM finance.bank_statements WHERE id = $1",
            seeded.statement_id,
        )
        .await,
        count(
            pool,
            "SELECT count(*) FROM finance.bank_statement_files WHERE id = $1",
            seeded.file_id,
        )
        .await,
        count(
            pool,
            "SELECT count(*) FROM finance.bank_statement_lines WHERE statement_id = $1",
            seeded.statement_id,
        )
        .await,
        count(
            pool,
            "SELECT count(*) FROM finance.statement_matches WHERE statement_id = $1",
            seeded.statement_id,
        )
        .await,
        count(
            pool,
            "SELECT count(*) FROM finance.statement_match_transactions t
             JOIN finance.statement_matches m ON m.id = t.match_id
             WHERE m.statement_id = $1",
            seeded.statement_id,
        )
        .await,
        count(
            pool,
            "SELECT count(*) FROM finance.statement_auto_exclusions WHERE statement_id = $1",
            seeded.statement_id,
        )
        .await,
        count(
            pool,
            "SELECT count(*) FROM finance.account_period_closes
             WHERE statement_id = $1 AND reopened_at IS NULL",
            seeded.statement_id,
        )
        .await,
    ]
}

#[sqlx::test(migrations = false)]
async fn deletes_an_expired_statement_of_a_closed_month_with_everything_but_its_close(
    pool: PgPool,
) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let account_id = account(&pool, company_id).await;
    let seeded = seed(
        &pool,
        company_id,
        account_id,
        day("2020-08-01"),
        day("2025-12-31"),
    )
    .await;
    let repository = PgStatementRetentionRepository::new(pool.clone());

    let purged = repository
        .purge_expired(day("2026-01-01"), 100, &action)
        .await
        .unwrap();

    assert_eq!(
        purged,
        vec![PurgedStatement {
            id: seeded.statement_id,
            company_id,
            account_id,
            month: day("2020-08-01"),
            sha256: vec![7u8; 32],
            line_count: 2,
            retain_until: day("2025-12-31"),
        }]
    );
    assert_eq!(remains(&pool, &seeded).await, [0, 0, 0, 0, 0, 0, 1]);
    let figures: (i64, i64, i32) = sqlx::query_as(
        "SELECT system_balance, compared_balance, matched_lines
         FROM finance.account_period_closes WHERE statement_id = $1",
    )
    .bind(seeded.statement_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(figures, (2000, 2000, 2));
}

#[sqlx::test(migrations = false)]
async fn keeps_a_statement_retained_through_today(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let account_id = account(&pool, company_id).await;
    let seeded = seed(
        &pool,
        company_id,
        account_id,
        day("2020-08-01"),
        day("2026-01-01"),
    )
    .await;
    let repository = PgStatementRetentionRepository::new(pool.clone());

    let purged = repository
        .purge_expired(day("2026-01-01"), 100, &action)
        .await
        .unwrap();

    assert!(purged.is_empty());
    assert_eq!(remains(&pool, &seeded).await, [1, 1, 2, 1, 1, 1, 1]);
}

#[sqlx::test(migrations = false)]
async fn takes_at_most_the_limit_the_oldest_first_across_companies(pool: PgPool) {
    migrate(&pool).await;
    let first_company = Uuid::now_v7();
    let second_company = Uuid::now_v7();
    let first_account = account(&pool, first_company).await;
    let second_account = account(&pool, second_company).await;
    let newest = seed(
        &pool,
        first_company,
        first_account,
        day("2020-09-01"),
        day("2025-12-31"),
    )
    .await;
    let oldest = seed(
        &pool,
        second_company,
        second_account,
        day("2019-08-01"),
        day("2024-12-31"),
    )
    .await;
    let middle = seed(
        &pool,
        first_company,
        first_account,
        day("2019-12-01"),
        day("2025-06-30"),
    )
    .await;
    let repository = PgStatementRetentionRepository::new(pool.clone());

    let purged = repository
        .purge_expired(day("2026-01-01"), 2, &action)
        .await
        .unwrap();

    assert_eq!(
        purged
            .iter()
            .map(|statement| statement.id)
            .collect::<Vec<_>>(),
        vec![oldest.statement_id, middle.statement_id]
    );
    assert_eq!(purged[0].company_id, second_company);
    assert_eq!(remains(&pool, &newest).await, [1, 1, 2, 1, 1, 1, 1]);
}

#[sqlx::test(migrations = false)]
async fn writes_one_audit_per_purged_statement_without_any_memo(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let account_id = account(&pool, company_id).await;
    let first = seed(
        &pool,
        company_id,
        account_id,
        day("2020-07-01"),
        day("2025-12-31"),
    )
    .await;
    let second = seed(
        &pool,
        company_id,
        account_id,
        day("2020-08-01"),
        day("2025-12-31"),
    )
    .await;
    let repository = PgStatementRetentionRepository::new(pool.clone());

    repository
        .purge_expired(day("2026-01-01"), 100, &action)
        .await
        .unwrap();

    for seeded in [&first, &second] {
        let audited: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = 'finance.bank_statement.purge'
               AND payload->'payload'->>'entity_id' = $1",
        )
        .bind(seeded.statement_id.to_string())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(audited, 1);
    }
    let leaked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox.events WHERE payload::text LIKE '%' || $1 || '%'",
    )
    .bind("JOAO")
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(leaked, 0);
}

#[sqlx::test(migrations = false)]
async fn skips_a_statement_another_transaction_holds(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let account_id = account(&pool, company_id).await;
    let held = seed(
        &pool,
        company_id,
        account_id,
        day("2020-07-01"),
        day("2025-12-31"),
    )
    .await;
    let free = seed(
        &pool,
        company_id,
        account_id,
        day("2020-08-01"),
        day("2025-12-31"),
    )
    .await;
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.bank_statements WHERE id = $1 FOR UPDATE")
        .bind(held.statement_id)
        .execute(&mut *holder)
        .await
        .unwrap();
    let repository = PgStatementRetentionRepository::new(pool.clone());

    let purged = repository
        .purge_expired(day("2026-01-01"), 100, &action)
        .await
        .unwrap();
    holder.rollback().await.unwrap();

    assert_eq!(
        purged
            .iter()
            .map(|statement| statement.id)
            .collect::<Vec<_>>(),
        vec![free.statement_id]
    );
    assert_eq!(remains(&pool, &held).await, [1, 1, 2, 1, 1, 1, 1]);
}

#[sqlx::test(migrations = false)]
async fn a_lock_held_on_a_line_times_out_as_contention_and_purges_nothing(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let account_id = account(&pool, company_id).await;
    let seeded = seed(
        &pool,
        company_id,
        account_id,
        day("2020-08-01"),
        day("2025-12-31"),
    )
    .await;
    let mut holder = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.bank_statement_lines WHERE statement_id = $1 FOR UPDATE")
        .bind(seeded.statement_id)
        .execute(&mut *holder)
        .await
        .unwrap();
    let repository = PgStatementRetentionRepository::new(pool.clone());

    let error = repository
        .purge_expired(day("2026-01-01"), 100, &action)
        .await
        .unwrap_err();
    holder.rollback().await.unwrap();

    assert!(
        matches!(&error, RepositoryError::Conflict(cause) if cause == shared_kernel::CONTENTION),
        "{error:?}"
    );
    assert_eq!(remains(&pool, &seeded).await, [1, 1, 2, 1, 1, 1, 1]);
}
