use sqlx::PgPool;
use uuid::Uuid;

const SHORTFALL_CHARGES_DOWN: &str =
    include_str!("../../../migrations/20261202100300_add_waiver_shortfall_charges.down.sql");
const SERVICE_ORIGIN_DOWN: &str =
    include_str!("../../../migrations/20261125100200_add_service_statement_title_origin.down.sql");

/// The migrations up to the intercompany ones as the latest: the later service statement
/// origins (ADR 0034) are taken back first, newest first, so these tests see the catalog they
/// were written for.
async fn migrate(pool: &PgPool) {
    super::testing::migrate(pool).await;
    for down in [SHORTFALL_CHARGES_DOWN, SERVICE_ORIGIN_DOWN] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(down))
            .execute(pool)
            .await
            .unwrap();
    }
}
const CATALOG_UP: &str =
    include_str!("../../../migrations/20261111190000_add_intercompany_payments_catalog.up.sql");
const CATALOG_DOWN: &str =
    include_str!("../../../migrations/20261111190000_add_intercompany_payments_catalog.down.sql");
const VALIDATE_UP: &str =
    include_str!("../../../migrations/20261111200000_validate_intercompany_checks.up.sql");
const VALIDATE_DOWN: &str =
    include_str!("../../../migrations/20261111200000_validate_intercompany_checks.down.sql");
const RECEIPTS_UP: &str =
    include_str!("../../../migrations/20261111210000_count_intercompany_receipts.up.sql");
const RECEIPTS_DOWN: &str =
    include_str!("../../../migrations/20261111210000_count_intercompany_receipts.down.sql");
const RECEIPT_KINDS: [&str; 2] = ["payment", "intercompany"];
const NO_RECEIPT_KINDS: [&str; 1] = ["offset"];
const RECEIPT_VIEWS: [&str; 4] = [
    "titles_missing_receipt",
    "titles_receipt_mismatch",
    "payment_proof_balances",
    "document_counting_links",
];
/// ADR 0024's settlements_kind_check as build/be-71-train-b's 20261110160000 writes it (its
/// credit_uses FK left out).
const CREDIT_SHAPE: &str = "ALTER TABLE finance.settlements ADD COLUMN credit_use_id UUID;
ALTER TABLE finance.settlements DROP CONSTRAINT settlements_kind_check;
ALTER TABLE finance.settlements
  ADD CONSTRAINT settlements_kind_check CHECK (
    (kind = 'payment' AND account_id IS NOT NULL AND offset_id IS NULL AND credit_use_id IS NULL)
    OR (kind = 'offset' AND account_id IS NULL AND offset_id IS NOT NULL AND credit_use_id IS NULL
        AND interest = 0 AND discount = 0)
    OR (kind = 'credit' AND account_id IS NULL AND offset_id IS NULL AND credit_use_id IS NOT NULL
        AND interest = 0 AND discount = 0)
  );";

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

async fn run(tx: &mut sqlx::PgConnection, sql: &str) -> Result<(), String> {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&mut *tx)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

async fn kinds(tx: &mut sqlx::PgConnection) -> (Vec<String>, String) {
    let definition: String = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conname = 'settlements_kind_check'",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let kinds: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT m[1] FROM regexp_matches($1, 'kind = ''([a-z_]+)''', 'g') AS m ORDER BY 1",
    )
    .bind(&definition)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    (kinds, definition)
}

async fn view(tx: &mut sqlx::PgConnection, name: &str) -> String {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT pg_get_viewdef('finance.{name}'::regclass)"
    )))
    .fetch_one(&mut *tx)
    .await
    .unwrap()
}

async fn index(tx: &mut sqlx::PgConnection, name: &str) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_indexes WHERE indexname = $1)")
        .bind(name)
        .fetch_one(&mut *tx)
        .await
        .unwrap()
}

fn every_settlement_kind() -> Vec<&'static str> {
    use crate::enterprise::entities::settlement::SettlementKind;
    let id = Uuid::nil();
    let all = [
        SettlementKind::Payment { account_id: id },
        SettlementKind::Offset { offset_id: id },
        SettlementKind::Intercompany { payment_id: id },
    ];
    for kind in all {
        match kind {
            SettlementKind::Payment { .. }
            | SettlementKind::Offset { .. }
            | SettlementKind::Intercompany { .. } => {}
        }
    }
    all.iter().map(|kind| kind.as_str()).collect()
}

#[sqlx::test(migrations = false)]
async fn delta8_c4_every_settlement_kind_is_accepted_and_decided_for_receipts(pool: PgPool) {
    migrate(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    let (live, definition) = kinds(&mut conn).await;

    for kind in every_settlement_kind() {
        assert!(
            live.iter().any(|live| live == kind),
            "{kind} refused by {definition}"
        );
    }
    for kind in &live {
        assert!(
            RECEIPT_KINDS.contains(&kind.as_str()) || NO_RECEIPT_KINDS.contains(&kind.as_str()),
            "settlement kind {kind} is neither a receipt kind nor a no-receipt kind: decide it"
        );
    }
    for name in RECEIPT_VIEWS {
        let text = view(&mut conn, name).await;
        for kind in RECEIPT_KINDS {
            assert!(
                text.contains(&format!("'{kind}'")),
                "{name} misses {kind}: {text}"
            );
        }
        for kind in NO_RECEIPT_KINDS {
            assert!(
                !text.contains(&format!("'{kind}'")),
                "{name} counts {kind}: {text}"
            );
        }
    }
    assert!(!index(&mut conn, "settlements_active_payment_idx").await);
    assert!(!index(&mut conn, "settlements_active_receipt_idx").await);
}

#[sqlx::test(migrations = false)]
async fn delta8_the_receipts_migration_round_trips_and_its_guards_refuse_another_branch_s_text(
    pool: PgPool,
) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();

    run(&mut tx, RECEIPTS_DOWN).await.unwrap();
    for name in RECEIPT_VIEWS {
        let text = view(&mut tx, name).await;
        assert!(
            !text.contains("intercompany") && text.contains("'payment'"),
            "{name}: {text}"
        );
    }
    assert!(index(&mut tx, "settlements_active_payment_idx").await);
    run(&mut tx, RECEIPTS_UP).await.unwrap();
    for name in RECEIPT_VIEWS {
        assert!(
            view(&mut tx, name).await.contains("'intercompany'"),
            "{name}"
        );
    }
    assert!(!index(&mut tx, "settlements_active_payment_idx").await);
    let refused = run(&mut tx, RECEIPTS_UP).await.unwrap_err();
    assert!(
        refused.contains("is not the add_documents text"),
        "{refused}"
    );
    tx.rollback().await.unwrap();

    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        "CREATE OR REPLACE VIEW finance.payment_proof_balances AS
         SELECT l.company_id, l.document_id,
                SUM(s.amount + s.interest - s.discount)::bigint AS linked_net_total,
                count(*) AS active_settlements
         FROM finance.document_links l
         JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
         WHERE l.unlinked_at IS NULL AND l.doc_type IN ('comprovante', 'recibo')
           AND s.deleted_at IS NULL AND s.kind IN ('payment', 'intercompany', 'credit')
         GROUP BY l.company_id, l.document_id",
    )
    .await
    .unwrap();
    let refused = run(&mut tx, RECEIPTS_DOWN).await.unwrap_err();
    assert!(
        refused.contains("payment_proof_balances is not 20261111210000's text"),
        "{refused}"
    );
    tx.rollback().await.unwrap();

    let mut tx = pool.begin().await.unwrap();
    for sql in [RECEIPTS_DOWN, VALIDATE_DOWN, CATALOG_DOWN] {
        run(&mut tx, sql).await.unwrap();
    }
    let refused = run(&mut tx, RECEIPTS_UP).await.unwrap_err();
    assert!(refused.contains("run 20261111190000 first"), "{refused}");
}

#[sqlx::test(migrations = false)]
async fn delta8_the_catalog_adds_intercompany_on_top_of_adr_0024_s_credit_kind_and_takes_only_it_back(
    pool: PgPool,
) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    for sql in [RECEIPTS_DOWN, VALIDATE_DOWN, CATALOG_DOWN] {
        run(&mut tx, sql).await.unwrap();
    }
    assert_eq!(kinds(&mut tx).await.0, ["offset", "payment"]);
    run(&mut tx, CREDIT_SHAPE).await.unwrap();

    for round in 0..2 {
        for sql in [CATALOG_UP, VALIDATE_UP, RECEIPTS_UP] {
            run(&mut tx, sql).await.unwrap();
        }
        let (live, definition) = kinds(&mut tx).await;
        assert_eq!(
            live,
            ["credit", "intercompany", "offset", "payment"],
            "round {round}"
        );
        assert!(
            definition.contains("(kind = 'intercompany'::text) AND (account_id IS NULL) AND (offset_id IS NULL) AND (credit_use_id IS NULL) AND (intercompany_payment_id IS NOT NULL)"),
            "{definition}"
        );
        assert!(
            definition.contains("(kind = 'credit'::text) AND (account_id IS NULL) AND (offset_id IS NULL) AND (credit_use_id IS NOT NULL) AND (intercompany_payment_id IS NULL)"),
            "{definition}"
        );
        for sql in [RECEIPTS_DOWN, VALIDATE_DOWN, CATALOG_DOWN] {
            run(&mut tx, sql).await.unwrap();
        }
        let (live, definition) = kinds(&mut tx).await;
        assert_eq!(live, ["credit", "offset", "payment"], "round {round}");
        assert!(
            definition.contains("credit_use_id IS NOT NULL"),
            "{definition}"
        );
    }

    run(
        &mut tx,
        "ALTER TABLE finance.settlements DROP CONSTRAINT settlements_kind_check;
         ALTER TABLE finance.settlements ADD CONSTRAINT settlements_kind_check
           CHECK (kind IN ('payment', 'offset', 'credit', 'gift'))",
    )
    .await
    .unwrap();
    let refused = run(&mut tx, CATALOG_UP).await.unwrap_err();
    assert!(
        refused.contains("settlements_kind_check is not in a known shape"),
        "{refused}"
    );
}

#[sqlx::test(migrations = false)]
async fn delta8_an_offset_settlement_never_counts_for_receipts(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let (offset_title, payment_title) = (Uuid::now_v7(), Uuid::now_v7());
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, "SET LOCAL session_replication_role = replica")
        .await
        .unwrap();
    for (title, kind, account, offset) in [
        (offset_title, "offset", None, Some(Uuid::now_v7())),
        (payment_title, "payment", Some(Uuid::now_v7()), None),
    ] {
        sqlx::query(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, account_id, offset_id, amount,
                interest, discount, settled_on, created_at, kind)
             VALUES ($1, $2, $3, 1, $4, $5, 100, 0, 0, '2026-11-11', now(), $6)",
        )
        .bind(Uuid::now_v7())
        .bind(company)
        .bind(title)
        .bind(account)
        .bind(offset)
        .bind(kind)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    let missing: Vec<Uuid> = sqlx::query_scalar(
        "SELECT title_id FROM finance.titles_missing_receipt WHERE company_id = $1",
    )
    .bind(company)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    assert_eq!(missing, [payment_title]);
}

/// ADR 0024's transactions_origin_check as build/be-71-train-b's 20261110160000 writes it.
const CREDIT_ORIGINS_SHAPE: &str =
    "ALTER TABLE finance.transactions DROP CONSTRAINT transactions_origin_check;
ALTER TABLE finance.transactions
  ADD CONSTRAINT transactions_origin_check CHECK (
    origin IN ('manual', 'settlement', 'transfer', 'customer_credit', 'credit_refund')
  );";
/// ADR 0012 Delta 1.2's titles_partner_check as build/be-71-train-b's 20261110210000 writes it.
const SALE_RECEIVABLE_SHAPE: &str =
    "ALTER TABLE finance.titles DROP CONSTRAINT titles_partner_check;
ALTER TABLE finance.titles
  ADD CONSTRAINT titles_partner_check
  CHECK (
    partner_id IS NOT NULL
    OR (kind = 'payable' AND origin = 'manual')
    OR (kind = 'receivable' AND origin = 'sale')
  );";

async fn literals(tx: &mut sqlx::PgConnection, name: &str) -> (Vec<String>, String) {
    let definition: String = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conname = $1",
    )
    .bind(name)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let literals: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT m[1] FROM regexp_matches($1, '''([a-z_]+)''', 'g') AS m ORDER BY 1",
    )
    .bind(&definition)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    (literals, definition)
}

async fn base_with(pool: &PgPool, shape: &str) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut tx = pool.begin().await.unwrap();
    for sql in [RECEIPTS_DOWN, VALIDATE_DOWN, CATALOG_DOWN, shape] {
        run(&mut tx, sql).await.unwrap();
    }
    tx
}

#[sqlx::test(migrations = false)]
async fn s1b_c1_the_catalog_adds_intercompany_on_top_of_adr_0024_s_credit_origins_and_takes_only_it_back(
    pool: PgPool,
) {
    migrate(&pool).await;
    let mut tx = base_with(&pool, CREDIT_ORIGINS_SHAPE).await;
    let credit = [
        "credit_refund",
        "customer_credit",
        "manual",
        "settlement",
        "transfer",
    ];
    assert_eq!(
        literals(&mut tx, "transactions_origin_check").await.0,
        credit
    );

    for round in 0..2 {
        for sql in [CATALOG_UP, VALIDATE_UP, RECEIPTS_UP] {
            run(&mut tx, sql).await.unwrap();
        }
        let (live, definition) = literals(&mut tx, "transactions_origin_check").await;
        assert_eq!(
            live,
            [
                "credit_refund",
                "customer_credit",
                "intercompany",
                "manual",
                "settlement",
                "transfer"
            ],
            "round {round}: {definition}"
        );
        for sql in [RECEIPTS_DOWN, VALIDATE_DOWN, CATALOG_DOWN] {
            run(&mut tx, sql).await.unwrap();
        }
        assert_eq!(
            literals(&mut tx, "transactions_origin_check").await.0,
            credit,
            "round {round}"
        );
    }

    run(
        &mut tx,
        "ALTER TABLE finance.transactions DROP CONSTRAINT transactions_origin_check;
         ALTER TABLE finance.transactions ADD CONSTRAINT transactions_origin_check
           CHECK (origin IN ('manual', 'settlement', 'transfer', 'gift'))",
    )
    .await
    .unwrap();
    let refused = run(&mut tx, CATALOG_UP).await.unwrap_err();
    assert!(
        refused.contains("transactions_origin_check is not in a known shape"),
        "{refused}"
    );
}

#[sqlx::test(migrations = false)]
async fn s1b_c1_the_catalog_adds_the_intercompany_branch_on_top_of_the_sale_receivable_branch_and_takes_only_it_back(
    pool: PgPool,
) {
    migrate(&pool).await;
    let mut tx = base_with(&pool, SALE_RECEIVABLE_SHAPE).await;
    let sale = ["manual", "payable", "receivable", "sale"];
    assert_eq!(literals(&mut tx, "titles_partner_check").await.0, sale);

    for round in 0..2 {
        for sql in [CATALOG_UP, VALIDATE_UP, RECEIPTS_UP] {
            run(&mut tx, sql).await.unwrap();
        }
        let (live, definition) = literals(&mut tx, "titles_partner_check").await;
        assert_eq!(
            live,
            [
                "intercompany_payable",
                "intercompany_receivable",
                "manual",
                "payable",
                "receivable",
                "sale"
            ],
            "round {round}: {definition}"
        );
        assert!(
            definition.contains("((kind = 'receivable'::text) AND (origin = 'sale'::text))"),
            "{definition}"
        );
        for sql in [RECEIPTS_DOWN, VALIDATE_DOWN, CATALOG_DOWN] {
            run(&mut tx, sql).await.unwrap();
        }
        let (live, definition) = literals(&mut tx, "titles_partner_check").await;
        assert_eq!(live, sale, "round {round}");
        assert!(
            definition.contains("((kind = 'receivable'::text) AND (origin = 'sale'::text))"),
            "{definition}"
        );
    }

    run(
        &mut tx,
        "ALTER TABLE finance.titles DROP CONSTRAINT titles_partner_check;
         ALTER TABLE finance.titles ADD CONSTRAINT titles_partner_check
           CHECK (partner_id IS NOT NULL OR origin = 'gift')",
    )
    .await
    .unwrap();
    let refused = run(&mut tx, CATALOG_UP).await.unwrap_err();
    assert!(
        refused.contains("titles_partner_check is not in a known shape"),
        "{refused}"
    );
}

#[sqlx::test(migrations = false)]
async fn s1b_t2_the_list_indexes_carry_the_idx_suffix(pool: PgPool) {
    migrate(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    for name in [
        "intercompany_payments_expense_list_idx",
        "intercompany_payments_account_list_idx",
    ] {
        assert!(index(&mut conn, name).await, "{name}");
    }
    assert!(!index(&mut conn, "intercompany_payments_expense_list").await);
}

#[sqlx::test(migrations = false)]
async fn c3_titles_origin_and_category_keys_take_only_the_intercompany_values_up_and_down(
    pool: PgPool,
) {
    migrate(&pool).await;
    let origins = [
        "brokerage",
        "employee_payment",
        "fixation",
        "freight",
        "input_purchase",
        "manual",
        "monthly_withholding",
        "purchase",
        "sale",
        "withdrawal",
    ];
    let keys = [
        "broker_commission",
        "drying_cleaning_fee",
        "freight",
        "grain_purchase",
        "grain_sale",
        "withheld_tax",
    ];
    let with = |base: &[&str]| -> Vec<String> {
        let mut all: Vec<String> = base.iter().map(|value| value.to_string()).collect();
        all.extend([
            "intercompany_payable".into(),
            "intercompany_receivable".into(),
        ]);
        all.sort();
        all
    };
    let mut tx = pool.begin().await.unwrap();
    for round in 0..2 {
        assert_eq!(
            literals(&mut tx, "titles_origin_check").await.0,
            with(&origins),
            "round {round}"
        );
        assert_eq!(
            literals(&mut tx, "categories_system_key_check").await.0,
            with(&keys),
            "round {round}"
        );
        for sql in [RECEIPTS_DOWN, VALIDATE_DOWN, CATALOG_DOWN] {
            run(&mut tx, sql).await.unwrap();
        }
        assert_eq!(
            literals(&mut tx, "titles_origin_check").await.0,
            origins,
            "round {round}"
        );
        assert_eq!(
            literals(&mut tx, "categories_system_key_check").await.0,
            keys,
            "round {round}"
        );
        for sql in [CATALOG_UP, VALIDATE_UP, RECEIPTS_UP] {
            run(&mut tx, sql).await.unwrap();
        }
    }
}

#[sqlx::test(migrations = false)]
async fn c3_an_unknown_titles_origin_or_category_key_shape_raises_and_changes_nothing(
    pool: PgPool,
) {
    migrate(&pool).await;
    for (name, table, column) in [
        ("titles_origin_check", "finance.titles", "origin"),
        (
            "categories_system_key_check",
            "finance.categories",
            "system_key",
        ),
    ] {
        let mut tx = pool.begin().await.unwrap();
        for sql in [RECEIPTS_DOWN, VALIDATE_DOWN, CATALOG_DOWN] {
            run(&mut tx, sql).await.unwrap();
        }
        run(
            &mut tx,
            &format!(
                "ALTER TABLE {table} DROP CONSTRAINT {name};
                 ALTER TABLE {table} ADD CONSTRAINT {name} CHECK ({column} IN ('manual', 'gift'))"
            ),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let before = literals(&mut conn, name).await;
        let tables_before = intercompany_table_count(&mut conn).await;

        let refused = run(&mut conn, &format!("BEGIN; {CATALOG_UP}; COMMIT;"))
            .await
            .unwrap_err();
        run(&mut conn, "ROLLBACK").await.unwrap();

        assert!(
            refused.contains(&format!("{name} is not in a known shape")),
            "{refused}"
        );
        assert_eq!(literals(&mut conn, name).await, before, "{name}");
        assert_eq!(
            intercompany_table_count(&mut conn).await,
            tables_before,
            "{name}"
        );

        let mut tx = pool.begin().await.unwrap();
        run(
            &mut tx,
            &format!(
                "ALTER TABLE {table} DROP CONSTRAINT {name};
                 ALTER TABLE {table} ADD CONSTRAINT {name} CHECK ({column} IN ({}))",
                if name == "titles_origin_check" {
                    "'manual', 'purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase', 'brokerage', 'monthly_withholding', 'employee_payment'"
                } else {
                    "'grain_purchase', 'grain_sale', 'freight', 'drying_cleaning_fee', 'broker_commission', 'withheld_tax'"
                }
            ),
        )
        .await
        .unwrap();
        for sql in [CATALOG_UP, VALIDATE_UP, RECEIPTS_UP] {
            run(&mut tx, sql).await.unwrap();
        }
        tx.commit().await.unwrap();
    }
}

async fn intercompany_table_count(conn: &mut sqlx::PgConnection) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'finance' AND table_name = 'intercompany_payments'",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap()
}
