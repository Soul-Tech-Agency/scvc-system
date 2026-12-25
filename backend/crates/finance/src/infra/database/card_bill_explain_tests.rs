//! ADR 0053 D4 and "Tests that must exist": the plans of the bills' reads and of the lookup that
//! `finance.check_card_transaction` makes at every commit, on an invented large company.
use std::time::Instant;

use shared_kernel::PageRequest;
use sqlx::{AssertSqlSafe, Connection, PgConnection, PgPool};
use uuid::Uuid;

use super::credit_card_repository::{PAYABLES_PAGE, PgCreditCardRepository, payables_sql};
use super::testing::migrate;
use super::title_repository::PgTitleRepository;
use crate::application::repositories::traits::credit_card_repository::CreditCardRepository;
use crate::application::repositories::traits::title_repository::{TitleFilter, TitleRepository};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::title_kind::TitleKind;

/// 10 cards, 10 years, 100 purchases a month each, in 2 installments; 100 thousand payments and
/// 20 thousand titles.
async fn seed(conn: &mut PgConnection, company_id: Uuid) {
    for sql in [
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         SELECT gen_random_uuid(), $1, 'Conta ' || n, CASE WHEN n > 10 THEN 'bank' ELSE 'card' END,
                0, '2016-01-01', now()
         FROM generate_series(1, 11) n",
        "INSERT INTO finance.cards
           (id, company_id, kind, brand, last_digits, bank_account_id, created_at)
         SELECT a.id, $1, 'credit', 'Bandeira Exemplo', '0000', bank.id, now()
         FROM finance.accounts a JOIN finance.accounts bank ON bank.company_id = $1
           AND bank.kind = 'bank'
         WHERE a.company_id = $1 AND a.kind = 'card'",
        "INSERT INTO finance.credit_cards (card_id, company_id, account_id, controlled_from)
         SELECT id, $1, id, '2016-01-01' FROM finance.accounts
         WHERE company_id = $1 AND kind = 'card'",
        "INSERT INTO finance.credit_card_terms (card_id, company_id, from_month, closing_day, due_day)
         SELECT card_id, $1, '2016-01-01', 25, 5 FROM finance.credit_cards WHERE company_id = $1",
        "INSERT INTO finance.card_bills (id, company_id, card_id, month, closes_on, due_on, created_at)
         SELECT gen_random_uuid(), $1, card_id, m::date, m::date + 24,
                (m + interval '1 month')::date + 4, now()
         FROM finance.credit_cards,
              generate_series('2016-01-01'::date, '2026-01-01', '1 month') m
         WHERE company_id = $1",
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, created_at)
         SELECT gen_random_uuid(), $1, c.card_id, 'out', 10000, m::date + 5, 'x', 'settlement',
                gen_random_uuid(), now()
         FROM finance.credit_cards c,
              generate_series('2016-01-01'::date, '2025-12-01', '1 month') m,
              generate_series(1, 100)
         WHERE c.company_id = $1",
        "INSERT INTO finance.card_entries (id, company_id, card_id, kind, transaction_id, created_at)
         SELECT id, $1, account_id, 'purchase', id, now() FROM finance.transactions
         WHERE company_id = $1",
        "INSERT INTO finance.card_installments (entry_id, number, company_id, bill_id, amount)
         SELECT t.id, part, $1, b.id, 5000
         FROM finance.transactions t CROSS JOIN generate_series(1, 2) part
         JOIN finance.card_bills b ON b.card_id = t.account_id
           AND b.month = (date_trunc('month', t.occurred_on)
                          + make_interval(months => part - 1))::date
         WHERE t.company_id = $1",
        "INSERT INTO finance.card_bill_payments
           (id, company_id, bill_id, amount, paid_on, bank_transaction_id, card_transaction_id,
            created_at)
         SELECT gen_random_uuid(), $1, id, 1000, due_on, gen_random_uuid(), gen_random_uuid(), now()
         FROM finance.card_bills CROSS JOIN generate_series(1, 83) WHERE company_id = $1",
        "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
         VALUES ($1, $1, 'Despesa', 'expense', now())",
        "INSERT INTO finance.titles
           (id, company_id, kind, description, category_id, origin, created_at)
         SELECT gen_random_uuid(), $1, 'payable', 'Conta ' || n, $1, 'manual',
                now() - make_interval(secs => n)
         FROM generate_series(1, 20000) n",
        "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         SELECT id, $1, 1, DATE '2026-01-01' + (abs(hashtext(id::text)) % 365), 20000,
                CASE WHEN abs(hashtext(id::text)) % 4 = 0 THEN 0 ELSE 20000 END
         FROM finance.titles WHERE company_id = $1",
    ] {
        sqlx::raw_sql(AssertSqlSafe(
            sql.replace("$1", &format!("'{company_id}'::uuid")),
        ))
        .execute(&mut *conn)
        .await
        .unwrap();
    }
}

async fn explain(conn: &mut PgConnection, mode: &str, execute: &str) -> String {
    sqlx::raw_sql(AssertSqlSafe(format!("SET plan_cache_mode = {mode}")))
        .execute(&mut *conn)
        .await
        .unwrap();
    let lines: Vec<String> =
        sqlx::query_scalar(AssertSqlSafe(format!("EXPLAIN (ANALYZE) {execute}")))
            .persistent(false)
            .fetch_all(conn)
            .await
            .unwrap();
    let plan = lines.join("\n");
    println!("{mode} {execute}\n{plan}\n");
    plan
}

#[sqlx::test(migrations = false)]
async fn the_bills_reads_hold_on_a_large_company(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let mut conn = pool.acquire().await.unwrap().detach();
    sqlx::raw_sql("SET session_replication_role = replica; SET jit = off")
        .execute(&mut conn)
        .await
        .unwrap();
    seed(&mut conn, company_id).await;
    seed(&mut conn, Uuid::now_v7()).await;
    sqlx::raw_sql("SET session_replication_role = origin; ANALYZE")
        .execute(&mut conn)
        .await
        .unwrap();

    let filter = TitleFilter {
        kind: Some(TitleKind::Payable),
        ..TitleFilter::default()
    };
    sqlx::raw_sql(AssertSqlSafe(format!(
        "PREPARE payables AS {}",
        payables_sql(&filter, PAYABLES_PAGE, 14)
    )))
    .execute(&mut conn)
    .await
    .unwrap();
    sqlx::raw_sql(
        "PREPARE uses (uuid) AS SELECT p.id FROM finance.card_bill_payments p
         JOIN finance.card_bills b ON b.id = p.bill_id
         JOIN finance.credit_cards c ON c.card_id = b.card_id
         WHERE $1 IN (p.card_transaction_id, p.bank_transaction_id) AND p.reversed_at IS NULL",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    let (paid, bill, card): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "SELECT p.bank_transaction_id, b.id, b.card_id FROM finance.card_bill_payments p
         JOIN finance.card_bills b ON b.id = p.bill_id WHERE p.company_id = $1 LIMIT 1",
    )
    .bind(company_id)
    .fetch_one(&mut conn)
    .await
    .unwrap();
    for mode in ["force_custom_plan", "force_generic_plan"] {
        explain(
            &mut conn,
            mode,
            &format!(
                "EXECUTE payables ('{company_id}', 'payable', NULL, NULL, NULL, NULL, NULL, NULL,
                                   current_date, NULL, NULL, 20, 0)"
            ),
        )
        .await;
        let lookup = explain(&mut conn, mode, &format!("EXECUTE uses ('{paid}')")).await;
        assert!(!lookup.contains("Seq Scan"), "{lookup}");
    }
    conn.close().await.unwrap();

    let repository = PgCreditCardRepository::new(pool.clone());
    let page = PageRequest::new(None, None).unwrap();
    let start = Instant::now();
    let payables = repository
        .payables(company_id, &filter, today(), &page)
        .await
        .unwrap();
    println!("payables {:?}", start.elapsed());
    let start = Instant::now();
    let titles = PgTitleRepository::new(pool.clone())
        .list(company_id, &filter, today(), &page)
        .await
        .unwrap();
    println!("titles {:?}", start.elapsed());
    let start = Instant::now();
    let figures = repository.figures(company_id, card).await.unwrap();
    println!("one card {:?}", start.elapsed());
    let start = Instant::now();
    let detail = repository.bill(company_id, bill).await.unwrap().unwrap();
    println!("one bill {:?}", start.elapsed());

    assert_eq!(titles.total, 20_000);
    assert_eq!(payables.total, 20_000 + 1_210);
    assert_eq!(figures.len(), 121);
    assert!(detail.lines.len() >= 100);
    assert_eq!(detail.payments.len(), 0, "their transactions are invented");
}
