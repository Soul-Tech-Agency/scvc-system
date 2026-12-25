use sqlx::{AssertSqlSafe, PgPool};

use super::testing::{migrate, reapply_after, revert_after};

const CARDS: &str = "20261224100000";
const CREDIT_CARD_CHECKS: &str = "20261226100100";
const UP: &str =
    include_str!("../../../migrations/20261226100000_add_credit_cards_and_bills.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20261226100000_add_credit_cards_and_bills.down.sql");

const COMPANY: &str = "00000000-0000-0000-0000-0000000000c1";

const EXISTING: &str = "
INSERT INTO finance.accounts
  (id, company_id, name, kind, opening_balance, opening_on, created_at)
VALUES
  ('00000000-0000-0000-0000-0000000000a1', '00000000-0000-0000-0000-0000000000c1', 'Banco',
   'bank', 1000000, '2026-01-01', now()),
  ('00000000-0000-0000-0000-0000000000a2', '00000000-0000-0000-0000-0000000000c1', 'Cartão antigo',
   'card', -5000, '2026-01-01', now());
INSERT INTO finance.cards
  (id, company_id, kind, name, brand, last_digits, bank_account_id, created_at)
VALUES
  ('00000000-0000-0000-0000-0000000000d1', '00000000-0000-0000-0000-0000000000c1', 'debit',
   'Débito', 'Bandeira', '0000', '00000000-0000-0000-0000-0000000000a1', now());
INSERT INTO finance.transactions
  (id, company_id, account_id, direction, amount, occurred_on, description, origin, origin_id,
   created_at)
SELECT gen_random_uuid(), '00000000-0000-0000-0000-0000000000c1',
       CASE WHEN n % 2 = 0 THEN '00000000-0000-0000-0000-0000000000a1'::uuid
            ELSE '00000000-0000-0000-0000-0000000000a2'::uuid END,
       CASE WHEN n % 3 = 0 THEN 'in' ELSE 'out' END, 100 + n, date '2025-12-01' + n, 'x',
       (ARRAY['settlement', 'transfer', 'intercompany'])[1 + n % 3], gen_random_uuid(), now()
FROM generate_series(1, 60) n;
INSERT INTO finance.transaction_cards (transaction_id, company_id, card_id, account_id)
SELECT id, company_id, '00000000-0000-0000-0000-0000000000d1', account_id
FROM finance.transactions WHERE account_id = '00000000-0000-0000-0000-0000000000a1' LIMIT 5;
INSERT INTO finance.account_period_closes
  (id, company_id, account_id, month, closed_by, closed_at, system_balance, compared_balance,
   compared_source, matched_lines)
SELECT gen_random_uuid(), '00000000-0000-0000-0000-0000000000c1',
       '00000000-0000-0000-0000-0000000000a2', month, gen_random_uuid(), now(), 0, 0, source, 0
FROM (VALUES (date '2025-10-01', 'ledger'), (date '2025-11-01', 'typed'),
             (date '2025-12-01', 'counted')) AS closed (month, source);
INSERT INTO finance.categories (id, company_id, name, kind, created_at)
VALUES ('00000000-0000-0000-0000-0000000000f1', '00000000-0000-0000-0000-0000000000c1', 'Energia',
        'expense', now());
INSERT INTO finance.titles
  (id, company_id, kind, description, category_id, origin, created_at)
VALUES ('00000000-0000-0000-0000-000000000101', '00000000-0000-0000-0000-0000000000c1', 'payable',
        'Conta de luz', '00000000-0000-0000-0000-0000000000f1', 'manual', now());
INSERT INTO finance.settlements
  (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
   settled_on, created_at, kind)
VALUES ('00000000-0000-0000-0000-000000000201', '00000000-0000-0000-0000-0000000000c1',
        '00000000-0000-0000-0000-000000000101', 1, '00000000-0000-0000-0000-0000000000a1', 100, 0,
        0, '2026-01-10', now(), 'payment');
INSERT INTO finance.documents (id, company_id, doc_type, created_by, created_at, updated_at)
VALUES
  ('00000000-0000-0000-0000-000000000301', '00000000-0000-0000-0000-0000000000c1', 'boleto',
   gen_random_uuid(), now(), now()),
  ('00000000-0000-0000-0000-000000000302', '00000000-0000-0000-0000-0000000000c1', 'comprovante',
   gen_random_uuid(), now(), now());
INSERT INTO finance.document_links
  (id, company_id, document_id, doc_type, target, title_id, settlement_id, linked_by, linked_at)
VALUES
  (gen_random_uuid(), '00000000-0000-0000-0000-0000000000c1',
   '00000000-0000-0000-0000-000000000301', 'boleto', 'title',
   '00000000-0000-0000-0000-000000000101', NULL, gen_random_uuid(), now()),
  (gen_random_uuid(), '00000000-0000-0000-0000-0000000000c1',
   '00000000-0000-0000-0000-000000000302', 'comprovante', 'settlement', NULL,
   '00000000-0000-0000-0000-000000000201', gen_random_uuid(), now());
";

const CREDIT_CARD: &str = "
INSERT INTO finance.cards
  (id, company_id, kind, brand, last_digits, bank_account_id, created_at)
VALUES
  ('00000000-0000-0000-0000-0000000000d2', '00000000-0000-0000-0000-0000000000c1', 'credit',
   'Bandeira', '0000', '00000000-0000-0000-0000-0000000000a1', now());
INSERT INTO finance.credit_cards (card_id, company_id, account_id, controlled_from)
VALUES ('00000000-0000-0000-0000-0000000000d2', '00000000-0000-0000-0000-0000000000c1',
        '00000000-0000-0000-0000-0000000000a2', '2026-02-01');
INSERT INTO finance.card_bills
  (id, company_id, card_id, month, closes_on, due_on, created_at)
VALUES ('00000000-0000-0000-0000-0000000000b1', '00000000-0000-0000-0000-0000000000c1',
        '00000000-0000-0000-0000-0000000000d2', '2026-02-01', '2026-02-25', '2026-03-05', now());
";

const PAYMENT: &str = "
INSERT INTO finance.transactions
  (id, company_id, account_id, direction, amount, occurred_on, description, origin, origin_id,
   created_at)
VALUES
  ('00000000-0000-0000-0000-000000000081', '00000000-0000-0000-0000-0000000000c1',
   '00000000-0000-0000-0000-0000000000a1', 'out', 100, '2026-03-01', 'x', 'card_bill',
   '00000000-0000-0000-0000-000000000091', now()),
  ('00000000-0000-0000-0000-000000000082', '00000000-0000-0000-0000-0000000000c1',
   '00000000-0000-0000-0000-0000000000a2', 'in', 100, '2026-03-01', 'x', 'card_bill',
   '00000000-0000-0000-0000-000000000091', now());
INSERT INTO finance.card_bill_payments
  (id, company_id, bill_id, amount, paid_on, bank_transaction_id, card_transaction_id, created_at)
VALUES ('00000000-0000-0000-0000-000000000091', '00000000-0000-0000-0000-0000000000c1',
        '00000000-0000-0000-0000-0000000000b1', 100, '2026-03-01',
        '00000000-0000-0000-0000-000000000081', '00000000-0000-0000-0000-000000000082', now());
";

const LINK: &str = "
INSERT INTO finance.document_links
  (id, company_id, document_id, doc_type, target, card_bill_payment_id, linked_by, linked_at)
VALUES
  (gen_random_uuid(), '00000000-0000-0000-0000-0000000000c1',
   '00000000-0000-0000-0000-000000000302', 'comprovante', 'card_bill_payment',
   '00000000-0000-0000-0000-000000000091', gen_random_uuid(), now());
";

const CHECKS: [&str; 6] = [
    "account_period_closes_compared_source_check",
    "cards_kind_check",
    "document_links_target_check",
    "document_links_target_shape_check",
    "document_links_type_target_check",
    "transactions_origin_check",
];

async fn run(pool: &PgPool, sql: &str) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(AssertSqlSafe(sql.to_string()))
        .execute(pool)
        .await
        .map(drop)
}

async fn before(pool: &PgPool) {
    migrate(pool).await;
    revert_after(pool, CARDS).await;
}

async fn contents(pool: &PgPool) -> Vec<String> {
    let mut rows = Vec::new();
    for table in [
        "accounts",
        "cards",
        "transactions",
        "transaction_cards",
        "account_period_closes",
        "document_links",
        "document_visible_links",
        "document_retention",
        "restricted_documents",
    ] {
        let table_rows: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT '{table} ' || (to_jsonb(t) - 'card_bill_payment_id')::text
             FROM finance.{table} t ORDER BY 1"
        )))
        .fetch_all(pool)
        .await
        .unwrap();
        rows.extend(table_rows);
    }
    rows
}

async fn checks(pool: &PgPool) -> Vec<(String, String, bool)> {
    sqlx::query_as(
        "SELECT conname::text, pg_get_constraintdef(oid), convalidated FROM pg_constraint
         WHERE conname = ANY ($1) ORDER BY conname",
    )
    .bind(CHECKS)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn guard(pool: &PgPool) -> String {
    sqlx::query_scalar(
        "SELECT pg_get_functiondef('finance.transactions_period_guard()'::regprocedure)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn existing_rows_survive_the_migration_and_its_way_back(pool: PgPool) {
    before(&pool).await;
    run(&pool, EXISTING).await.unwrap();
    let (rows, old_checks, old_guard) = (
        contents(&pool).await,
        checks(&pool).await,
        guard(&pool).await,
    );

    reapply_after(&pool, CARDS).await;

    assert_eq!(contents(&pool).await, rows);
    let widened = checks(&pool).await;
    assert_eq!(widened.len(), CHECKS.len());
    assert!(widened.iter().all(|(.., valid)| *valid), "{widened:?}");
    assert_ne!(widened, old_checks);
    assert_ne!(guard(&pool).await, old_guard);

    revert_after(&pool, CARDS).await;

    assert_eq!(contents(&pool).await, rows);
    assert_eq!(checks(&pool).await, old_checks);
    assert_eq!(guard(&pool).await, old_guard);
}

#[sqlx::test(migrations = false)]
async fn a_card_account_without_bills_behaves_as_before(pool: PgPool) {
    before(&pool).await;
    run(&pool, EXISTING).await.unwrap();
    reapply_after(&pool, CARDS).await;

    run(
        &pool,
        "UPDATE finance.transactions SET amount = amount + 1
         WHERE account_id = '00000000-0000-0000-0000-0000000000a2'
           AND occurred_on >= '2026-01-01';
         INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, created_at)
         VALUES (gen_random_uuid(), '00000000-0000-0000-0000-0000000000c1',
                 '00000000-0000-0000-0000-0000000000a2', 'out', 1, '2026-01-10', 'x', 'settlement',
                 gen_random_uuid(), now());",
    )
    .await
    .unwrap();
    let closed = run(
        &pool,
        "UPDATE finance.transactions SET amount = amount + 1
         WHERE account_id = '00000000-0000-0000-0000-0000000000a2'
           AND occurred_on < '2026-01-01'",
    )
    .await
    .unwrap_err();

    assert_eq!(
        closed.as_database_error().and_then(|error| error.code()),
        Some("SC001".into())
    );
}

#[sqlx::test(migrations = false)]
async fn the_migration_stops_at_a_check_it_does_not_know(pool: PgPool) {
    before(&pool).await;

    for (table, name, text) in [
        (
            "transactions",
            "transactions_origin_check",
            "origin IN ('manual', 'settlement', 'transfer', 'intercompany', 'other')",
        ),
        (
            "account_period_closes",
            "account_period_closes_compared_source_check",
            "compared_source IN ('ledger', 'typed', 'counted', 'other')",
        ),
        (
            "document_links",
            "document_links_target_check",
            "target IN ('title', 'settlement', 'other')",
        ),
        (
            "document_links",
            "document_links_target_shape_check",
            "title_id IS NOT NULL OR settlement_id IS NOT NULL",
        ),
        (
            "document_links",
            "document_links_type_target_check",
            "target = 'title' OR doc_type = 'recibo'",
        ),
    ] {
        let refused = run(
            &pool,
            &format!(
                "ALTER TABLE finance.{table} DROP CONSTRAINT {name},
                   ADD CONSTRAINT {name} CHECK ({text});
                 {UP}"
            ),
        )
        .await
        .unwrap_err()
        .to_string();

        assert!(
            refused.contains(&format!("{name} is not in a known shape")),
            "{refused}"
        );
        let left: bool =
            sqlx::query_scalar("SELECT to_regclass('finance.credit_cards') IS NOT NULL")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(!left);
    }
}

#[sqlx::test(migrations = false)]
async fn the_way_back_refuses_while_there_is_a_card_a_payment_a_link_or_a_close(pool: PgPool) {
    before(&pool).await;
    run(&pool, EXISTING).await.unwrap();
    reapply_after(&pool, CARDS).await;
    let forced = |sql: &str| {
        format!(
            "SET LOCAL session_replication_role = replica; {sql}
             SET LOCAL session_replication_role = origin; {DOWN}"
        )
    };
    let transaction = |origin: &str| {
        format!(
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                origin_id, created_at)
             VALUES (gen_random_uuid(), '{COMPANY}', '00000000-0000-0000-0000-0000000000a1', 'out',
                     1, '2026-01-10', 'x', '{origin}', gen_random_uuid(), now());"
        )
    };

    for (sql, reason) in [
        (CREDIT_CARD.to_string(), "holds credit cards"),
        (
            CREDIT_CARD
                .replace("'credit',", "'debit',")
                .replace("company_id, kind, brand", "company_id, kind, name, brand")
                .replace("'Bandeira'", "'Outro', 'Bandeira'"),
            "holds credit cards",
        ),
        (transaction("card_bill"), "holds card bill payments"),
        (transaction("card_refund"), "holds card bill payments"),
        (LINK.to_string(), "holds links to bill payments"),
        (
            "INSERT INTO finance.account_period_closes
               (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                compared_balance, compared_source, matched_lines)
             VALUES (gen_random_uuid(), '00000000-0000-0000-0000-0000000000c1',
                     '00000000-0000-0000-0000-0000000000a2', '2026-01-01', gen_random_uuid(),
                     now(), 0, 0, 'bill', 0);"
                .to_string(),
            "holds closes compared with a bill",
        ),
    ] {
        let refused = run(&pool, &forced(&sql)).await.unwrap_err().to_string();
        assert!(
            refused.contains(reason) && refused.contains("roll forward"),
            "{refused}"
        );
    }
    revert_after(&pool, CREDIT_CARD_CHECKS).await;
    run(&pool, DOWN).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_link_to_a_payment_names_only_it_and_takes_a_receipt(pool: PgPool) {
    before(&pool).await;
    run(&pool, EXISTING).await.unwrap();
    reapply_after(&pool, CARDS).await;
    run(&pool, &format!("{CREDIT_CARD}{PAYMENT}{LINK}"))
        .await
        .unwrap();

    for (sql, constraint) in [
        (
            LINK.to_string(),
            "document_links_live_card_bill_payment_key",
        ),
        (
            LINK.replace("'00000000-0000-0000-0000-000000000091'", "NULL"),
            "document_links_target_shape_check",
        ),
        (
            LINK.replace("'card_bill_payment',", "'settlement',"),
            "document_links_target_shape_check",
        ),
        (
            LINK.replace("000000000302", "000000000301")
                .replace("'comprovante'", "'boleto'"),
            "document_links_type_target_check",
        ),
        (
            LINK.replace("000000000091", "000000000092"),
            "document_links_card_bill_payment_fkey",
        ),
    ] {
        let refused = run(&pool, &sql).await.unwrap_err();
        assert_eq!(
            refused
                .as_database_error()
                .and_then(|error| error.constraint()),
            Some(constraint),
            "{sql}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_retention_counts_an_unlinked_payment_with_the_view_unchanged(pool: PgPool) {
    before(&pool).await;
    run(&pool, EXISTING).await.unwrap();
    reapply_after(&pool, CARDS).await;
    run(
        &pool,
        &format!(
            "{CREDIT_CARD}{PAYMENT}{LINK}
             UPDATE finance.document_links
             SET unlinked_at = '2026-04-10T15:00:00Z', unlinked_by = gen_random_uuid()
             WHERE target = 'card_bill_payment';"
        ),
    )
    .await
    .unwrap();

    let unlinked_on: Option<String> = sqlx::query_scalar(
        "SELECT last_unlinked_on::text FROM finance.document_retention
         WHERE document_id = '00000000-0000-0000-0000-000000000302'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(unlinked_on.as_deref(), Some("2026-04-10"));
}
