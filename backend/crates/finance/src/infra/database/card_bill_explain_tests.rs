//! ADR 0053 D4 and "Tests that must exist": the plans of the bills' reads and of the lookup that
//! `finance.check_card_transaction` makes at every commit, on an invented large company.
use std::time::Instant;

use shared_kernel::PageRequest;
use sqlx::{AssertSqlSafe, Connection, PgConnection, PgPool};
use uuid::Uuid;

use super::credit_card_repository::{
    IS_REFUNDED, PAYABLES_PAGE, PgCreditCardRepository, payables_sql,
};
use super::dashboard_chart_queries::{
    find_categories_by_month, find_paid_by_partner, find_totals_of_plantings,
};
use super::document_repository::restricted_in;
use super::payroll_queries::{find_payroll_titles, find_unlinked_payroll_titles};
use super::queries::{find_category_expenses, find_payroll_record_ids};
use super::repositories;
use super::shareholder_repository::TITLE_LINES;
use super::testing::migrate;
use super::title_repository::PgTitleRepository;
use crate::application::repositories::traits::credit_card_repository::CreditCardRepository;
use crate::application::repositories::traits::document_repository::{DocumentFilter, Visibility};
use crate::application::repositories::traits::title_repository::{TitleFilter, TitleRepository};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::category_kind::CategoryKind;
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
        payables_sql(&filter, PAYABLES_PAGE, 15)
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
                                   current_date, NULL, NULL, NULL, 20, 0)"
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
    let detail = repository
        .bill(company_id, bill, &[])
        .await
        .unwrap()
        .unwrap();
    println!("one bill {:?}", start.elapsed());

    assert_eq!(titles.total, 20_000);
    assert_eq!(payables.total, 20_000 + 1_210);
    assert_eq!(figures.len(), 121);
    assert!(detail.lines.len() >= 100);
    assert_eq!(detail.payments.len(), 0, "their transactions are invented");
}

/// 5 thousand titles, 10 thousand settlements, 100 categories, 2 thousand purchases with a card
/// and a refund of each one, 13 thousand manual expenses, 3 thousand of them charges of the card
/// with 500 refunds and 100 more by category, 2 thousand documents and one per bill's payment.
async fn seed_refunds(conn: &mut PgConnection, company_id: Uuid) {
    for sql in [
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         SELECT md5($1::text || kind)::uuid, $1, kind, kind, 0, '2026-01-01', now()
         FROM unnest(ARRAY['bank', 'card']) kind",
        "INSERT INTO finance.cards
           (id, company_id, kind, brand, last_digits, bank_account_id, created_at)
         SELECT md5($1::text || 'card')::uuid, $1, 'credit', 'Bandeira Exemplo', '0000',
                md5($1::text || 'bank')::uuid, now()",
        "INSERT INTO finance.credit_cards (card_id, company_id, account_id, controlled_from)
         SELECT id, $1, id, '2026-01-01' FROM finance.cards WHERE company_id = $1",
        "INSERT INTO finance.card_bills (id, company_id, card_id, month, closes_on, due_on, created_at)
         SELECT gen_random_uuid(), $1, card_id, m::date, m::date + 24,
                (m + interval '1 month')::date + 4, now()
         FROM finance.credit_cards, generate_series('2026-01-01'::date, '2026-12-01', '1 month') m
         WHERE company_id = $1",
        "INSERT INTO finance.categories (id, company_id, name, kind, is_payroll, created_at)
         SELECT md5($1::text || n)::uuid, $1, 'Categoria ' || n, 'expense', n <= 3, now()
         FROM generate_series(1, 100) n",
        "INSERT INTO finance.titles
           (id, company_id, kind, partner_id, description, category_id, origin, created_at,
            planting_id)
         SELECT gen_random_uuid(), $1, 'payable', md5($1::text || 'p' || n % 50)::uuid,
                'Conta ' || n, md5($1::text || (1 + n % 100))::uuid, 'manual', now(),
                CASE WHEN n % 7 = 0 THEN md5($1::text || 'plantio' || n % 20)::uuid END
         FROM generate_series(1, 5000) n",
        "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         SELECT id, $1, 1, DATE '2026-01-01' + (abs(hashtext(id::text)) % 365), 20000, 20000
         FROM finance.titles WHERE company_id = $1",
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
            settled_on, created_at, kind)
         SELECT gen_random_uuid(), $1, t.id, 1,
                md5($1::text || CASE WHEN n = 1 AND abs(hashtext(t.id::text)) % 5 < 2
                                     THEN 'card' ELSE 'bank' END)::uuid,
                10000, 0, 0, DATE '2026-01-01' + (abs(hashtext(t.id::text)) % 330), now(), 'payment'
         FROM finance.titles t CROSS JOIN generate_series(1, 2) n
         WHERE t.company_id = $1",
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, created_at)
         SELECT gen_random_uuid(), $1, account_id, 'out', 10000, settled_on, 'Conta', 'settlement',
                id, now()
         FROM finance.settlements WHERE company_id = $1",
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            category_id, created_at)
         SELECT gen_random_uuid(), $1,
                md5($1::text || CASE WHEN n <= 3000 THEN 'card' ELSE 'bank' END)::uuid, 'out', 1,
                DATE '2026-01-01' + n % 330, 'Despesa', 'manual',
                md5($1::text || (1 + n % 100))::uuid, now()
         FROM generate_series(1, 13000) n",
        "INSERT INTO finance.expense_refunds
           (id, company_id, origin, origin_id, amount, refunded_on, created_at)
         (SELECT gen_random_uuid(), $1, 'transaction', id, 1, occurred_on + 20, now()
          FROM finance.transactions
          WHERE company_id = $1 AND origin = 'manual' AND account_id = md5($1::text || 'card')::uuid
          LIMIT 500)
         UNION ALL
         SELECT gen_random_uuid(), $1, 'category', md5($1::text || n)::uuid, 1, '2026-06-01', now()
         FROM generate_series(1, 100) n",
        "INSERT INTO finance.expense_refunds
           (id, company_id, origin, origin_id, amount, refunded_on, created_at)
         SELECT gen_random_uuid(), $1, 'settlement', id, 100, settled_on + 20, now()
         FROM finance.settlements
         WHERE company_id = $1 AND account_id = md5($1::text || 'card')::uuid",
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, created_at)
         SELECT gen_random_uuid(), $1, md5($1::text || 'card')::uuid, 'in', amount, refunded_on,
                'Reembolso', 'card_refund', id, now()
         FROM finance.expense_refunds WHERE company_id = $1",
        "INSERT INTO finance.card_entries (id, company_id, card_id, kind, transaction_id, created_at)
         SELECT id, $1, account_id, CASE origin WHEN 'settlement' THEN 'purchase' WHEN 'manual' THEN 'charge'
                                               ELSE 'credit' END,
                id, now()
         FROM finance.transactions
         WHERE company_id = $1 AND account_id = md5($1::text || 'card')::uuid",
        "INSERT INTO finance.card_installments (entry_id, number, company_id, bill_id, amount)
         SELECT t.id, 1, $1, b.id, CASE t.direction WHEN 'out' THEN t.amount ELSE -t.amount END
         FROM finance.transactions t
         JOIN finance.card_bills b ON b.card_id = t.account_id
           AND b.month = date_trunc('month', t.occurred_on)::date
         WHERE t.company_id = $1",
        "INSERT INTO finance.card_bill_payments
           (id, company_id, bill_id, amount, paid_on, bank_transaction_id, card_transaction_id,
            created_at)
         SELECT id, $1, id, 1000, due_on, gen_random_uuid(), gen_random_uuid(), now()
         FROM finance.card_bills WHERE company_id = $1",
        "INSERT INTO finance.documents
           (id, company_id, doc_type, version, created_by, created_at, updated_at)
         SELECT id, $1, 'comprovante', 0, $1, now(), now()
         FROM (SELECT id FROM finance.card_bills WHERE company_id = $1
               UNION ALL
               (SELECT id FROM finance.settlements WHERE company_id = $1 ORDER BY id LIMIT 2000)) d",
        "INSERT INTO finance.document_versions
           (id, company_id, document_id, number, media, content_type, size_bytes, sha256,
            uploaded_by, uploaded_at)
         SELECT gen_random_uuid(), $1, id, 1, 'pdf', 'application/pdf', 100,
                encode(sha256(id::text::bytea), 'hex'), $1, now()
         FROM finance.documents WHERE company_id = $1",
        "INSERT INTO finance.document_links
           (id, company_id, document_id, doc_type, target, settlement_id, card_bill_payment_id,
            linked_by, linked_at)
         SELECT gen_random_uuid(), $1, d.id, 'comprovante',
                CASE WHEN b.id IS NULL THEN 'settlement' ELSE 'card_bill_payment' END,
                CASE WHEN b.id IS NULL THEN d.id END, b.id, $1, now()
         FROM finance.documents d LEFT JOIN finance.card_bills b ON b.id = d.id
         WHERE d.company_id = $1",
        "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $1)",
        "INSERT INTO finance.shareholder_bill_marks
           (id, company_id, title_id, partner_id, marked_by, marked_at)
         SELECT gen_random_uuid(), $1, id, $1, $1, now()
         FROM (SELECT DISTINCT title_id AS id FROM finance.settlements
               WHERE company_id = $1 AND account_id = md5($1::text || 'card')::uuid) t",
    ] {
        sqlx::raw_sql(AssertSqlSafe(
            sql.replace("$1", &format!("'{company_id}'::uuid")),
        ))
        .execute(&mut *conn)
        .await
        .unwrap();
    }
}

/// A thousand payments of the company $2 with the card of the company $1.
async fn seed_shared_card(conn: &mut PgConnection, company_id: Uuid, other: Uuid) {
    for sql in [
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, created_at)
         SELECT id, $1, md5($1::text || 'card')::uuid, 'out', 10000, settled_on, 'Conta',
                'intercompany', id, now()
         FROM finance.settlements WHERE company_id = $2 ORDER BY id LIMIT 1000",
        "INSERT INTO finance.card_entries (id, company_id, card_id, kind, transaction_id, created_at)
         SELECT id, $1, account_id, 'purchase', id, now() FROM finance.transactions
         WHERE company_id = $1 AND origin = 'intercompany'",
        "INSERT INTO finance.card_installments (entry_id, number, company_id, bill_id, amount)
         SELECT t.id, 1, $1, b.id, t.amount
         FROM finance.transactions t
         JOIN finance.card_bills b ON b.card_id = t.account_id
           AND b.month = date_trunc('month', t.occurred_on)::date
         WHERE t.company_id = $1 AND t.origin = 'intercompany'",
        "INSERT INTO finance.intercompany_payments
           (id, expense_company_id, settlement_id, payable_title_id, account_company_id,
            account_id, transaction_id, receivable_title_id, expense_company_name,
            account_company_name, account_name, description, net_amount, settled_on, created_by,
            created_at, payroll)
         SELECT id, $2, id, gen_random_uuid(), $1, account_id, id, gen_random_uuid(),
                'Companhia B', 'Companhia A', 'Cartão Exemplo', 'Conta', amount, occurred_on, $1,
                now(), false
         FROM finance.transactions WHERE company_id = $1 AND origin = 'intercompany'",
    ] {
        sqlx::raw_sql(AssertSqlSafe(
            sql.replace("$1", &format!("'{company_id}'::uuid"))
                .replace("$2", &format!("'{other}'::uuid")),
        ))
        .execute(&mut *conn)
        .await
        .unwrap();
    }
}

/// The plans of the reads that subtract the refunds go to the server's log, from the statements the
/// application runs.
#[sqlx::test(migrations = false)]
async fn the_reads_that_subtract_refunds_hold_on_a_large_company(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let mut conn = pool.acquire().await.unwrap().detach();
    sqlx::raw_sql("SET session_replication_role = replica; SET jit = off")
        .execute(&mut conn)
        .await
        .unwrap();
    seed_refunds(&mut conn, company_id).await;
    let other = Uuid::now_v7();
    seed_refunds(&mut conn, other).await;
    seed_shared_card(&mut conn, company_id, other).await;
    sqlx::raw_sql("SET session_replication_role = origin; ANALYZE")
        .execute(&mut conn)
        .await
        .unwrap();
    sqlx::raw_sql(AssertSqlSafe(format!(
        "PREPARE is_refunded (uuid, uuid) AS {IS_REFUNDED}"
    )))
    .execute(&mut conn)
    .await
    .unwrap();
    let purchase: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.card_entries WHERE company_id = $1 AND kind = 'purchase' LIMIT 1",
    )
    .bind(company_id)
    .fetch_one(&mut conn)
    .await
    .unwrap();
    for mode in ["force_custom_plan", "force_generic_plan"] {
        let plan = explain(
            &mut conn,
            mode,
            &format!("EXECUTE is_refunded ('{purchase}', '{company_id}')"),
        )
        .await;
        assert!(
            plan.contains("expense_refunds_origin_idx")
                && !plan.contains("Seq Scan")
                && !plan.contains("BitmapOr"),
            "{plan}"
        );
    }
    conn.close().await.unwrap();

    let options = pool.connect_options().as_ref().clone().options([
        ("session_preload_libraries", "auto_explain"),
        ("auto_explain.log_min_duration", "0"),
        ("auto_explain.log_analyze", "on"),
        ("auto_explain.log_buffers", "on"),
        ("jit", "off"),
    ]);
    let logged = PgPool::connect_with(options).await.unwrap();
    let repositories = repositories(&logged);
    let (from, to) = ("2026-01-01".parse().unwrap(), "2026-12-31".parse().unwrap());
    let start = Instant::now();
    let categories = repositories
        .categories
        .report(company_id, from, to)
        .await
        .unwrap();
    println!("category totals {:?}", start.elapsed());
    let ids: Vec<Uuid> = categories.iter().map(|line| line.category_id).collect();
    let start = Instant::now();
    let expenses = find_category_expenses(&logged, company_id, &ids, from, to)
        .await
        .unwrap();
    println!("category expenses {:?}", start.elapsed());
    let start = Instant::now();
    let records = find_payroll_record_ids(&logged, company_id).await.unwrap();
    println!("payroll records {:?}", start.elapsed());
    let start = Instant::now();
    let (documents, _) = repositories
        .documents
        .list(
            company_id,
            &DocumentFilter::default(),
            Visibility {
                titles: true,
                settlements: true,
                payroll: false,
            },
            &[],
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    println!("documents {:?}", start.elapsed());
    let start = Instant::now();
    let bills: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM finance.card_bills WHERE company_id = $1")
            .bind(company_id)
            .fetch_all(&pool)
            .await
            .unwrap();
    let mut conn = logged.acquire().await.unwrap();
    let restricted = restricted_in(&mut conn, company_id, &bills, &[])
        .await
        .unwrap();
    println!("restricted {:?}", start.elapsed());
    let start = Instant::now();
    let in_view: Vec<Uuid> = sqlx::query_scalar(
        "SELECT document_id FROM finance.restricted_documents WHERE company_id = $1",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    println!("restricted by the view {:?}", start.elapsed());
    assert!(!in_view.is_empty());
    let start = Instant::now();
    let position = repositories
        .shareholders
        .position(company_id, Some(company_id), 500)
        .await
        .unwrap();
    println!("shareholder {:?}", start.elapsed());

    let next = "2027-01-01".parse().unwrap();
    let (payroll, partners): (Vec<Uuid>, Vec<Uuid>) = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT t.id, t.partner_id FROM finance.titles t
         JOIN finance.categories c ON c.id = t.category_id
         WHERE t.company_id = $1 AND c.is_payroll",
    )
    .bind(company_id)
    .fetch_all(&pool)
    .await
    .unwrap()
    .into_iter()
    .unzip();
    let plantings: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT planting_id FROM finance.titles
         WHERE company_id = $1 AND planting_id IS NOT NULL",
    )
    .bind(company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let start = Instant::now();
    let titles = find_payroll_titles(&logged, company_id, &payroll)
        .await
        .unwrap();
    println!("payroll titles {:?}", start.elapsed());
    let start = Instant::now();
    let unlinked = find_unlinked_payroll_titles(&logged, company_id, &partners, from, to)
        .await
        .unwrap();
    println!("unlinked payroll titles {:?}", start.elapsed());
    let start = Instant::now();
    let by_month =
        find_categories_by_month(&mut conn, company_id, CategoryKind::Expense, from, next)
            .await
            .unwrap();
    println!("categories by month {:?}", start.elapsed());
    let start = Instant::now();
    let paid = find_paid_by_partner(&mut conn, company_id, from, next)
        .await
        .unwrap();
    println!("paid by partner {:?}", start.elapsed());
    let start = Instant::now();
    let planted = find_totals_of_plantings(&mut conn, company_id, &plantings, true)
        .await
        .unwrap();
    println!("totals of plantings {:?}", start.elapsed());
    assert_eq!((titles.len(), unlinked.len()), (150, 150));
    assert!(!by_month.is_empty() && !paid.is_empty());
    assert_eq!((planted.len(), plantings.len()), (20, 20));

    let done: i64 = categories.iter().map(|line| line.done).sum();
    let refunds = position.lines_of(company_id).paid_bills.items.len();
    assert_eq!((categories.len(), expenses.len()), (100, 100));
    assert!(done < 100_000_000 && done > 99_000_000, "{done}");
    assert!(!records.is_empty() && !documents.is_empty());
    assert!(!restricted.is_empty());
    assert_eq!(refunds, 500);
}

/// 20 thousand titles of 400 partners in each of two companies, 400 of them owed to a person.
#[sqlx::test(migrations = false)]
async fn what_is_owed_to_a_partner_is_read_by_the_partner_index(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let mut conn = pool.acquire().await.unwrap().detach();
    sqlx::raw_sql("SET session_replication_role = replica; SET jit = off")
        .execute(&mut conn)
        .await
        .unwrap();
    for company in [company_id, Uuid::now_v7()] {
        for sql in [
            "INSERT INTO finance.titles
               (id, company_id, kind, description, partner_id, category_id, origin, created_at)
             SELECT gen_random_uuid(), $1, 'payable', 'Conta ' || n,
                    md5($1::text || n % 400)::uuid, $1, 'manual', now() - make_interval(secs => n)
             FROM generate_series(1, 20000) n",
            "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
             SELECT id, $1, 1, DATE '2026-01-01', 20000, 0
             FROM finance.titles WHERE company_id = $1",
            "INSERT INTO finance.title_reimbursements
               (id, company_id, title_id, installment_number, partner_id, paid_on, created_at)
             SELECT gen_random_uuid(), $1, id, 1, md5($1::text || (n + 200) % 400)::uuid, '2026-01-10', now()
             FROM (SELECT id, row_number() OVER () AS n
                   FROM (SELECT id FROM finance.titles WHERE company_id = $1 LIMIT 400) t) owed",
        ] {
            sqlx::raw_sql(AssertSqlSafe(
                sql.replace("$1", &format!("'{company}'::uuid")),
            ))
            .execute(&mut conn)
            .await
            .unwrap();
        }
    }
    sqlx::raw_sql("SET session_replication_role = origin; ANALYZE")
        .execute(&mut conn)
        .await
        .unwrap();
    let partner: Uuid = sqlx::query_scalar(
        "SELECT partner_id FROM finance.title_reimbursements WHERE company_id = $1 LIMIT 1",
    )
    .bind(company_id)
    .fetch_one(&mut conn)
    .await
    .unwrap();
    let filter = TitleFilter {
        kind: Some(TitleKind::Payable),
        partner_id: Some(partner),
        ..TitleFilter::default()
    };
    for statement in [
        format!(
            "PREPARE payables AS {}",
            payables_sql(&filter, PAYABLES_PAGE, 15)
        ),
        format!(
            "PREPARE position (uuid, uuid[]) AS {TITLE_LINES}
             SELECT partner_id, kind, COUNT(*), SUM(open_amount) FROM lines GROUP BY 1, 2"
        ),
    ] {
        sqlx::raw_sql(AssertSqlSafe(statement))
            .execute(&mut conn)
            .await
            .unwrap();
    }

    let mut plans = Vec::new();
    for execute in [
        format!(
            "EXECUTE payables ('{company_id}', 'payable', '{partner}', NULL, NULL, NULL, NULL, NULL,
                               current_date, NULL, NULL, NULL, 20, 0)"
        ),
        format!("EXECUTE position ('{company_id}', ARRAY['{partner}']::uuid[])"),
    ] {
        plans.push(explain(&mut conn, "force_custom_plan", &execute).await);
    }
    conn.close().await.unwrap();

    for plan in plans {
        assert!(plan.contains("titles_partner_idx"), "{plan}");
        assert!(!plan.contains("hashed SubPlan"), "{plan}");
    }
}
