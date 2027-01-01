//! Amendment 3, M4: the real `GET /titles` list and totals SQL with the documents filters,
//! under a generic plan with bound parameters, over two seeded companies.
use sqlx::PgPool;
use uuid::Uuid;

use super::testing::migrate;
use super::title_repository::filtered_sql;
use crate::application::repositories::traits::title_repository::{Presence, TitleFilter};

const TITLES: i64 = 50_000;
const DOCUMENTS: i64 = 30_000;

async fn seed(pool: &PgPool, company_id: Uuid, titles: i64, documents: i64) {
    let category = Uuid::now_v7();
    let account = Uuid::now_v7();
    for sql in [
        "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
         VALUES ($2, $1, 'Despesa', 'expense', now())",
        "INSERT INTO finance.accounts (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($3, $1, 'Caixa', 'cash', 0, '2026-01-01', now())",
        "INSERT INTO finance.titles (id, company_id, kind, partner_id, description, category_id, origin, created_at)
         SELECT gen_random_uuid(), $1, 'payable', gen_random_uuid(), 'Conta ' || n, $2, 'manual',
                now() - make_interval(secs => n)
         FROM generate_series(1, $4) AS n",
        "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         SELECT id, company_id, 1, DATE '2026-01-01' + (abs(hashtext(id::text)) % 365), 20000, 20000
         FROM finance.titles WHERE company_id = $1",
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
            settled_on, created_at, kind)
         SELECT gen_random_uuid(), $1, t.id, 1, $3, 10000, 0, 0, DATE '2026-06-01', now(), 'payment'
         FROM finance.titles t CROSS JOIN generate_series(1, 2)
         WHERE t.company_id = $1",
        "INSERT INTO finance.intercompany_payments
           (id, expense_company_id, settlement_id, payable_title_id, expense_company_name,
            account_company_name, account_name, description, net_amount, settled_on, created_by,
            created_at, deleted_at, deleted_by)
         SELECT gen_random_uuid(), $1, gen_random_uuid(), gen_random_uuid(), 'B', 'A', 'Cartão',
                t.id::text, 10000, DATE '2026-06-01', gen_random_uuid(), now(),
                CASE WHEN abs(hashtext(t.id::text)) % 80 = 1 THEN now() END,
                CASE WHEN abs(hashtext(t.id::text)) % 80 = 1 THEN gen_random_uuid() END
         FROM finance.titles t
         WHERE t.company_id = $1 AND abs(hashtext(t.id::text)) % 20 = 1",
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
            settled_on, created_at, kind, intercompany_payment_id, deleted_at)
         SELECT p.settlement_id, $1, p.description::uuid, 1, NULL, 10000, 0, 0, p.settled_on,
                now(), 'intercompany', p.id, p.deleted_at
         FROM finance.intercompany_payments p WHERE p.expense_company_id = $1",
        "INSERT INTO finance.documents (id, company_id, doc_type, version, created_by, created_at, updated_at)
         SELECT gen_random_uuid(), $1, 'comprovante', 0, gen_random_uuid(), now(), now()
         FROM generate_series(1, $5)",
        "INSERT INTO finance.document_versions
           (id, company_id, document_id, number, media, content_type, size_bytes, sha256,
            uploaded_by, uploaded_at)
         SELECT gen_random_uuid(), $1, d.id, 1, 'pdf', 'application/pdf', 100,
                encode(sha256(d.id::text::bytea), 'hex'), d.created_by, now()
         FROM finance.documents d WHERE d.company_id = $1",
        "INSERT INTO finance.document_payment_proofs (document_id, company_id, doc_type, source, amount)
         SELECT d.id, $1, 'comprovante', 'manual', 10000 + (row_number() OVER () % 2)
         FROM finance.documents d WHERE d.company_id = $1",
        // ADR 0018 M2 / L5: a tenth of the titles made from a note, half of those notes active
        // in the projection, so the view's third NOT EXISTS reads real rows.
        "UPDATE finance.titles SET fiscal_invoice_id = gen_random_uuid()
         WHERE company_id = $1 AND abs(hashtext(id::text)) % 10 = 0",
        "INSERT INTO finance.fiscal_notes
           (invoice_id, company_id, direction, status, source_version, updated_at)
         SELECT fiscal_invoice_id, $1, 'received',
                CASE WHEN abs(hashtext(id::text)) % 20 = 0 THEN 'active' ELSE 'inactive' END,
                1, now()
         FROM finance.titles WHERE company_id = $1 AND fiscal_invoice_id IS NOT NULL",
        "ANALYZE finance.documents, finance.settlements",
        "WITH d AS MATERIALIZED (
           SELECT id, created_by, row_number() OVER (ORDER BY id) AS n
           FROM finance.documents WHERE company_id = $1),
         s AS MATERIALIZED (
           SELECT id, row_number() OVER (ORDER BY id) AS n
           FROM finance.settlements WHERE company_id = $1)
         INSERT INTO finance.document_links
           (id, company_id, document_id, doc_type, target, settlement_id, linked_by, linked_at)
         SELECT gen_random_uuid(), $1, d.id, 'comprovante', 'settlement', s.id, d.created_by, now()
         FROM d JOIN s USING (n)",
    ] {
        let sql = sql
            .replace("$1", &format!("'{company_id}'::uuid"))
            .replace("$2", &format!("'{category}'::uuid"))
            .replace("$3", &format!("'{account}'::uuid"))
            .replace("$4", &titles.to_string())
            .replace("$5", &documents.to_string());
        // The local Postgres build has no LLVM; JIT plays no part in the plan shape.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("SET jit = off; {sql}")))
            .execute(pool)
            .await
            .unwrap();
    }
}

const LIST_TAIL: &str = " SELECT t.id FROM filtered f JOIN finance.titles t ON t.id = f.id
     ORDER BY f.next_due_on ASC NULLS LAST, t.created_at DESC, t.id DESC LIMIT $13 OFFSET $14";
const TOTALS_TAIL: &str = " SELECT count(*), COALESCE(SUM(open_amount), 0)::bigint,
     COALESCE(SUM(overdue_amount), 0)::bigint FROM filtered";

/// Never sequentially scanned (DBA L-1, with a realistic number of companies).
const STRICT: [&str; 4] = [
    "document_links",
    "documents",
    "document_versions",
    "settlements",
];
/// A cost-based hash of the satellite is acceptable (DBA Info 13), but the company qual must
/// reach the scan.
const SCOPED: [&str; 3] = [
    "document_payment_proofs",
    "document_invoices",
    "fiscal_notes",
];
const SMALL_COMPANIES: usize = 20;

async fn plan(
    pool: &PgPool,
    name: &str,
    sql: &str,
    company_id: Uuid,
    list: bool,
) -> (String, Vec<f64>) {
    let mut conn = pool.acquire().await.unwrap();
    sqlx::query("SET plan_cache_mode = force_generic_plan")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("SET jit = off")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "PREPARE {name} (uuid, text, uuid, uuid, text, uuid, date, date, date, text, uuid, uuid{}) AS {sql}",
        if list { ", bigint, bigint" } else { "" }
    )))
    .execute(&mut *conn)
    .await
    .unwrap();
    let arguments = format!(
        "'{company_id}', NULL, NULL, NULL, NULL, NULL, NULL, NULL, DATE '2026-11-05', NULL, NULL, NULL{}",
        if list { ", 20, 0" } else { "" }
    );
    let lines: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, TIMING OFF, COSTS OFF) EXECUTE {name}({arguments})"
    )))
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    // DBA L-2: client-side times of three runs, no per-node timing.
    let mut times = Vec::new();
    for _ in 0..3 {
        let started = std::time::Instant::now();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("EXECUTE {name}({arguments})")))
            .execute(&mut *conn)
            .await
            .unwrap();
        times.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    (lines.join("\n"), times)
}

#[sqlx::test(migrations = false)]
async fn the_documents_filters_use_the_partial_indexes_under_a_generic_plan(pool: PgPool) {
    migrate(&pool).await;
    let company_a = Uuid::now_v7();
    let company_b = Uuid::now_v7();
    seed(&pool, company_a, TITLES, DOCUMENTS).await;
    seed(&pool, company_b, TITLES, DOCUMENTS).await;
    for _ in 0..SMALL_COMPANIES {
        seed(&pool, Uuid::now_v7(), 1_000, 600).await;
    }
    sqlx::raw_sql("SET jit = off; ANALYZE")
        .execute(&pool)
        .await
        .unwrap();

    let filters = [
        ("baseline", TitleFilter::default()),
        (
            "without_pay",
            TitleFilter {
                hide_pay: true,
                ..TitleFilter::default()
            },
        ),
        (
            "receipt_without",
            TitleFilter {
                receipt: Some(Presence::Without),
                ..TitleFilter::default()
            },
        ),
        (
            "receipt_with",
            TitleFilter {
                receipt: Some(Presence::With),
                ..TitleFilter::default()
            },
        ),
        (
            "invoice_without",
            TitleFilter {
                invoice: Some(Presence::Without),
                ..TitleFilter::default()
            },
        ),
        (
            "mismatch",
            TitleFilter {
                mismatch: true,
                ..TitleFilter::default()
            },
        ),
        (
            "combined",
            TitleFilter {
                receipt: Some(Presence::With),
                invoice: Some(Presence::Without),
                mismatch: true,
                ..TitleFilter::default()
            },
        ),
    ];
    let mut report = Vec::new();
    for (name, filter) in &filters {
        for (kind, tail, list) in [("list", LIST_TAIL, true), ("totals", TOTALS_TAIL, false)] {
            let sql = filtered_sql(filter, tail, if list { 15 } else { 13 });
            let (text, times) = plan(&pool, &format!("{name}_{kind}"), &sql, company_a, list).await;
            // The view's DISTINCT keeps the set evaluated once; a semi join probes it per title.
            assert!(
                *name != "mismatch" || !text.contains("Nested Loop Semi Join"),
                "{name} {kind}: the mismatch view is probed per title\n{text}"
            );
            let lines: Vec<&str> = text.lines().collect();
            let mut scoped = 0;
            for (index, line) in lines.iter().enumerate() {
                for table in STRICT {
                    assert!(
                        !line.contains(&format!("Seq Scan on {table} ")),
                        "{name} {kind}: sequential scan on {table}\n{text}"
                    );
                }
                let Some(table) = SCOPED
                    .iter()
                    .find(|table| line.contains(&format!("Seq Scan on {table} ")))
                else {
                    continue;
                };
                let filter = lines
                    .get(index + 1)
                    .filter(|next| next.trim_start().starts_with("Filter:"))
                    .copied()
                    .unwrap_or_default();
                assert!(
                    filter.contains("company_id = $1"),
                    "{name} {kind}: sequential scan on {table} across companies\n{text}"
                );
                scoped += 1;
            }
            let partial = [
                "document_links_live_settlement_idx",
                "document_links_company_settlement_idx",
                "document_links_company_title_idx",
                "document_links_live_title_idx",
                "settlements_active_receipt_idx",
                "settlements_company_idx",
                "settlements_title_idx",
            ]
            .iter()
            .filter(|index| text.contains(*index))
            .copied()
            .collect::<Vec<_>>();
            if name.starts_with("receipt_") {
                eprintln!("M4 plan {name} {kind}:\n{text}");
            }
            report.push(format!(
                "{name} {kind}: median {:.1} ms (min {:.1}, max {:.1}), scoped satellite scans {scoped}, partial indexes {partial:?}",
                times[1], times[0], times[2]
            ));
        }
    }
    // Recheck L-B: the sticky branch of a company-wide set does not read every company's rows.
    let mut conn = pool.acquire().await.unwrap();
    sqlx::raw_sql(
        "SET plan_cache_mode = force_generic_plan;
         PREPARE restricted_set (uuid) AS
           SELECT document_id FROM finance.restricted_documents WHERE company_id = $1",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    let lines: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "EXPLAIN (COSTS OFF) EXECUTE restricted_set('{company_a}')"
    )))
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("documents_restricted_sticky_idx")),
        "{}",
        lines.join("\n")
    );
    eprintln!(
        "M4 generic-plan timings (company A of 2 large + {SMALL_COMPANIES} small, {TITLES} titles, {} settlements, {DOCUMENTS} documents each):\n{}",
        TITLES * 2,
        report.join("\n")
    );
}
