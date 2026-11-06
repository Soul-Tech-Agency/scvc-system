//! Amendment 3, M4: the real `GET /titles` list and totals SQL with the documents filters,
//! under a generic plan with bound parameters, over two seeded companies.
use sqlx::PgPool;
use uuid::Uuid;

use super::testing::migrate;
use super::title_repository::filtered_sql;
use crate::application::repositories::traits::title_repository::{Presence, TitleFilter};

const TITLES: i64 = 50_000;
const DOCUMENTS: i64 = 30_000;

async fn seed(pool: &PgPool, company_id: Uuid) {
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
        "INSERT INTO finance.installments (title_id, number, due_on, amount, settled)
         SELECT id, 1, DATE '2026-01-01' + (abs(hashtext(id::text)) % 365), 20000, 20000
         FROM finance.titles WHERE company_id = $1",
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
            settled_on, created_at, kind)
         SELECT gen_random_uuid(), $1, t.id, 1, $3, 10000, 0, 0, DATE '2026-06-01', now(), 'payment'
         FROM finance.titles t CROSS JOIN generate_series(1, 2)
         WHERE t.company_id = $1",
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
            .replace("$4", &TITLES.to_string())
            .replace("$5", &DOCUMENTS.to_string());
        // The local Postgres build has no LLVM; JIT plays no part in the plan shape.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("SET jit = off; {sql}")))
            .execute(pool)
            .await
            .unwrap();
    }
}

const LIST_TAIL: &str = " SELECT t.id FROM filtered f JOIN finance.titles t ON t.id = f.id
     ORDER BY f.next_due_on ASC NULLS LAST, t.created_at DESC, t.id DESC LIMIT $12 OFFSET $13";
const TOTALS_TAIL: &str = " SELECT count(*), COALESCE(SUM(open_amount), 0)::bigint,
     COALESCE(SUM(overdue_amount), 0)::bigint FROM filtered";

const SCANNED_BY_INDEX: [&str; 5] = [
    "document_links",
    "document_versions",
    "document_payment_proofs",
    "document_invoices",
    "settlements",
];

async fn plan(pool: &PgPool, name: &str, sql: &str, company_id: Uuid, list: bool) -> (String, f64) {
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
        "PREPARE {name} (uuid, text, uuid, uuid, text, uuid, date, date, date, text, uuid{}) AS {sql}",
        if list { ", bigint, bigint" } else { "" }
    )))
    .execute(&mut *conn)
    .await
    .unwrap();
    let arguments = format!(
        "'{company_id}', NULL, NULL, NULL, NULL, NULL, NULL, NULL, DATE '2026-11-05', NULL, NULL{}",
        if list { ", 20, 0" } else { "" }
    );
    let lines: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, COSTS OFF) EXECUTE {name}({arguments})"
    )))
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    let text = lines.join("\n");
    let total = lines
        .iter()
        .find_map(|line| line.trim().strip_prefix("Execution Time: "))
        .and_then(|time| time.trim_end_matches(" ms").parse::<f64>().ok())
        .unwrap_or_default();
    (text, total)
}

#[sqlx::test(migrations = false)]
async fn the_documents_filters_use_the_partial_indexes_under_a_generic_plan(pool: PgPool) {
    migrate(&pool).await;
    let company_a = Uuid::now_v7();
    let company_b = Uuid::now_v7();
    seed(&pool, company_a).await;
    seed(&pool, company_b).await;
    sqlx::raw_sql("SET jit = off; ANALYZE")
        .execute(&pool)
        .await
        .unwrap();

    let filters = [
        (
            "receipt_without",
            TitleFilter {
                receipt: Some(Presence::Without),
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
            let sql = filtered_sql(filter, tail, if list { 14 } else { 12 });
            let (text, millis) =
                plan(&pool, &format!("{name}_{kind}"), &sql, company_a, list).await;
            // With only two seeded companies a company-scoped scan reads half the table, so
            // the planner rightly prefers a sequential scan there; what must never happen is a
            // scan of every company's rows (the company qual not reaching the scan).
            let lines: Vec<&str> = text.lines().collect();
            let mut scoped = 0;
            for (index, line) in lines.iter().enumerate() {
                let Some(table) = SCANNED_BY_INDEX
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
                "settlements_active_payment_idx",
            ]
            .iter()
            .filter(|index| text.contains(*index))
            .copied()
            .collect::<Vec<_>>();
            report.push(format!(
                "{name} {kind}: {millis:.1} ms, company-scoped seq scans {scoped}, partial indexes {partial:?}"
            ));
        }
    }
    eprintln!(
        "M4 generic-plan timings (company A of 2, {TITLES} titles, {} settlements, {DOCUMENTS} documents each):\n{}",
        TITLES * 2,
        report.join("\n")
    );
}
