use chrono::Duration;
use shared_kernel::Caller;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::offset_purpose_migration_tests::{barter, contract, later_migrations, sale};
use super::repositories as pg_repositories;
use super::testing::{migrate, reapply_after, revert_after};
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::Kit;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const BEFORE_N1A: &str = "20261211120100";
const BEFORE_PAIRS: &str = "20270107130000";
const BEFORE_REVERSAL: &str = "20270108120100";
const BEFORE_UNDONE: &str = "20270118100000";
const BEFORE_REOPENED: &str = "20270207000000";
const BEFORE_LONG_TEXTS: &str = "20270213000000";
const BEFORE_LEFT_MONTH: &str = "20270304100000";
const ADD_UP: &str =
    include_str!("../../../migrations/20270108130000_add_offsets_reversal_purpose.up.sql");
const ADD_DOWN: &str =
    include_str!("../../../migrations/20270108130000_add_offsets_reversal_purpose.down.sql");
const VALIDATE_UP: &str =
    include_str!("../../../migrations/20270108130100_validate_offsets_reversal_purpose.up.sql");
const VALIDATE_DOWN: &str =
    include_str!("../../../migrations/20270108130100_validate_offsets_reversal_purpose.down.sql");
const UNDONE_DOWN: &str =
    include_str!("../../../migrations/20270119120000_add_offsets_undone_reasons.down.sql");
const REOPENED_DOWN: &str = include_str!(
    "../../../migrations/20270207100000_add_offsets_contract_reopened_reason.down.sql"
);
const LEFT_MONTH_DOWN: &str = include_str!(
    "../../../migrations/20270305100000_add_offsets_withholding_left_month_reason.down.sql"
);
const REFUNDS_UP: &str =
    include_str!("../../../migrations/20261226100600_add_intercompany_refunds.up.sql");

const GUARD: &str = "SELECT finance.assert_offsets_checks_known();";
const LIVE_MD5: &str = "efdd05b45c893e84d28aeca85b0b1277";
const REVERSAL_MD5: &str = "c05c6ddec9dbcbd075b434b7ff219008";
const QA_CHECKS: [&str; 5] = [
    "offsets_purpose_check",
    "offsets_purpose_shape",
    "offsets_reason_check",
    "offsets_reversal_reason_check",
    "offsets_reversal_shape",
];
const LIVE_PURPOSES: [&str; 7] = [
    "barter",
    "creditor_forgave",
    "encontro",
    "intercompany_not_charged",
    "intercompany_refund",
    "not_charged",
    "paid_by_other",
];
const LIVE_PURPOSE_CHECK: &str = "CHECK ((purpose = ANY (ARRAY['barter'::text, 'creditor_forgave'::text, 'encontro'::text, 'not_charged'::text, 'paid_by_other'::text, 'intercompany_refund'::text, 'intercompany_not_charged'::text])))";
const SHAPE_V2: &str = "CHECK ((((purpose = 'barter'::text) AND (contract_id IS NOT NULL) AND (sale_id IS NOT NULL)) OR ((purpose <> 'barter'::text) AND (contract_id IS NULL) AND (sale_id IS NULL) AND (allocation_id IS NULL) AND (reason IS NOT NULL) AND (created_by IS NOT NULL)) OR ((purpose = 'reversal'::text) AND (contract_id IS NULL) AND (reason IS NOT NULL) AND (reason_code IS NOT NULL) AND ((allocation_id IS NULL) OR (sale_id IS NOT NULL)) AND (deleted_at IS NULL) AND (reversed_by IS NULL) AND (reversal_reason IS NULL))))";
const REASON_CODE_CHECK: &str = "CHECK (((reason_code IS NULL) OR ((purpose = 'reversal'::text) AND (reason_code = ANY (ARRAY['ticket_reversed'::text, 'allocation_ended'::text, 'sale_canceled'::text, 'buyer_changed'::text, 'remainder_repriced'::text, 'fixation_released'::text])))))";
const BASE_CODES: &str = "'ticket_reversed', 'allocation_ended', 'sale_canceled', 'buyer_changed', 'remainder_repriced', 'fixation_released'";
const CANONICAL_CODES: &str = "ARRAY['ticket_reversed', 'allocation_ended', 'sale_canceled', 'buyer_changed', 'remainder_repriced', 'fixation_released', 'commission_reversed', 'grain_debt_charge_reversed', 'service_ticket_reverted', 'withholding_left_month', 'contract_changed']";

async fn run(conn: &mut PgConnection, sql: &str) -> Result<(), String> {
    sqlx::raw_sql(AssertSqlSafe(sql.to_string()))
        .execute(&mut *conn)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

async fn definition(conn: &mut PgConnection, name: &str) -> Option<(String, bool)> {
    sqlx::query_as(
        "SELECT pg_get_constraintdef(oid), convalidated FROM pg_constraint
         WHERE conrelid = 'finance.offsets'::regclass AND conname = $1",
    )
    .bind(name)
    .fetch_optional(&mut *conn)
    .await
    .unwrap()
}

async fn purposes(conn: &mut PgConnection) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT m[1] FROM pg_constraint c,
                regexp_matches(pg_get_constraintdef(c.oid), '''([a-z_]+)''::text', 'g') AS m
         WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_purpose_check'
         ORDER BY 1",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap()
}

async fn guard_md5(conn: &mut PgConnection) -> Option<String> {
    sqlx::query_scalar(
        "SELECT md5(pg_get_functiondef(p.oid)) FROM pg_proc p
         JOIN pg_namespace n ON n.oid = p.pronamespace
         WHERE n.nspname = 'finance' AND p.proname = 'assert_offsets_checks_known'",
    )
    .fetch_optional(&mut *conn)
    .await
    .unwrap()
}

async fn has_reason_code(conn: &mut PgConnection) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_attribute
                         WHERE attrelid = 'finance.offsets'::regclass AND attname = 'reason_code'
                           AND NOT attisdropped)",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap()
}

async fn one_zero_a_down(conn: &mut PgConnection) -> Result<(), String> {
    run(conn, VALIDATE_DOWN).await?;
    run(conn, ADD_DOWN).await
}

async fn before_reversal(pool: &PgPool) {
    migrate(pool).await;
    revert_after(pool, BEFORE_REVERSAL).await;
}

fn replace_reason_codes(check: &str) -> String {
    format!(
        "ALTER TABLE finance.offsets DROP CONSTRAINT offsets_reason_code_check,
           ADD CONSTRAINT offsets_reason_code_check {check} NOT VALID"
    )
}

fn rebuild_reason_codes(add: &str, remove: &str, validated: bool) -> String {
    let not_valid = if validated { "" } else { " NOT VALID" };
    format!(
        "DO $$
DECLARE codes text[];
BEGIN
  SELECT array_agg(m[1]) INTO codes
    FROM pg_constraint c,
         regexp_matches(pg_get_constraintdef(c.oid), '''([a-z_]+)''::text', 'g') AS m
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_reason_code_check'
     AND m[1] <> 'reversal';
  EXECUTE format(
    'ALTER TABLE finance.offsets DROP CONSTRAINT offsets_reason_code_check,
       ADD CONSTRAINT offsets_reason_code_check
         CHECK (reason_code IS NULL OR (purpose = ''reversal'' AND reason_code IN (%s))){not_valid}',
    (SELECT string_agg(quote_literal(code), ', '
                       ORDER BY array_position({CANONICAL_CODES}, code))
       FROM (SELECT DISTINCT code FROM unnest(codes || ARRAY[{add}]::text[]) AS code
              WHERE code <> ALL (ARRAY[{remove}]::text[])) AS kept));
END $$;"
    )
}

struct Step {
    name: &'static str,
    up: String,
    down: String,
}

fn steps() -> Vec<Step> {
    let [_, transaction_link, intercompany] = later_migrations();
    vec![
        Step {
            name: "1-0a",
            up: format!("{ADD_UP}\n{VALIDATE_UP}"),
            down: format!("{VALIDATE_DOWN}\n{ADD_DOWN}"),
        },
        Step {
            name: intercompany.name,
            up: intercompany.up,
            down: intercompany.down,
        },
        Step {
            name: transaction_link.name,
            up: transaction_link.up,
            down: transaction_link.down,
        },
        Step {
            name: "G3b",
            up: format!(
                "{GUARD}
{}
ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_reason_code_check;
{GUARD}",
                rebuild_reason_codes("'grain_debt_charge_reversed'", "''", false)
            ),
            down: format!(
                "{GUARD}\n{}\n{GUARD}",
                rebuild_reason_codes("", "'grain_debt_charge_reversed'", true)
            ),
        },
    ]
}

fn permutations(items: &[usize]) -> Vec<Vec<usize>> {
    if items.len() <= 1 {
        return vec![items.to_vec()];
    }
    let mut all = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let mut rest = items.to_vec();
        rest.remove(index);
        for mut tail in permutations(&rest) {
            tail.insert(0, *item);
            all.push(tail);
        }
    }
    all
}

fn position(order: &[usize], step: usize) -> usize {
    order.iter().position(|index| *index == step).unwrap()
}

async fn not_charged_row(conn: &mut PgConnection) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
         VALUES ($1, $2, 500, '2026-12-14', now(), 'not_charged', 'Cliente quitou por fora', $2)",
    )
    .bind(id)
    .bind(Uuid::now_v7())
    .execute(&mut *conn)
    .await
    .unwrap();
    id
}

async fn title(pool: &PgPool, kit: &Kit) -> Title {
    let repositories = pg_repositories(pool);
    let category = kit.income();
    let audited = || {
        Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            Uuid::now_v7(),
        ))
    };
    let mut first = audited();
    first.categories = kit
        .store
        .state()
        .categories
        .clone()
        .into_iter()
        .map(Stored::New)
        .collect();
    assert!(repositories.unit_of_work.commit(first).await.unwrap());
    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(kit.buyer),
        description: "Venda de soja",
        category_id: category.id(),
        origin: TitleOrigin::Manual,
        installments: vec![InstallmentDraft {
            due_on: today() + Duration::days(10),
            amount: 900,
        }],
    })
    .unwrap();
    let mut second = audited();
    second.titles.push(Stored::New(title.clone()));
    assert!(repositories.unit_of_work.commit(second).await.unwrap());
    title
}

async fn insert_reversal(
    conn: &mut PgConnection,
    company_id: Uuid,
    amount: i64,
) -> Result<Uuid, String> {
    let id = Uuid::now_v7();
    run(
        conn,
        &format!(
            "INSERT INTO finance.offsets
               (id, company_id, amount, settled_on, created_at, purpose, reason, reason_code)
             VALUES ('{id}', '{company_id}', {amount}, '2026-12-16', now(), 'reversal',
                     'Venda cancelada', 'sale_canceled')"
        ),
    )
    .await?;
    Ok(id)
}

async fn insert_settlement(
    conn: &mut PgConnection,
    company_id: Uuid,
    title_id: Uuid,
    offset_id: Uuid,
    amount: i64,
) -> Result<Uuid, String> {
    let id = Uuid::now_v7();
    run(
        conn,
        &format!(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, amount, interest, discount,
                settled_on, created_at, kind, offset_id)
             VALUES ('{id}', '{company_id}', '{title_id}', 1, {amount}, 0, 0, '2026-12-16', now(),
                     'offset', '{offset_id}')"
        ),
    )
    .await?;
    Ok(id)
}

async fn committed_reversal(pool: &PgPool, kit: &Kit, title: &Title) -> (Uuid, Uuid) {
    let mut tx = pool.begin().await.unwrap();
    let offset = insert_reversal(&mut tx, kit.company_id, 500).await.unwrap();
    let settlement = insert_settlement(&mut tx, kit.company_id, title.id(), offset, 500)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    (offset, settlement)
}

fn purging(company_id: Uuid) -> String {
    format!("SELECT set_config('finance.purging_company', '{company_id}:' || txid_current(), true)")
}

#[sqlx::test(migrations = false)]
async fn up_down_up_keeps_every_row_and_the_down_leaves_the_checks_validated(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let contract_id = contract(&pool, &kit).await;
    let sale_id = sale(&pool, &kit).await;
    barter(&pool, &kit, contract_id, sale_id, false).await;
    barter(&pool, &kit, contract_id, sale_id, true).await;
    not_charged_row(&mut pool.acquire().await.unwrap()).await;
    let snapshot = "SELECT (to_jsonb(o) - 'reason_code' - 'purchase_id')::text FROM finance.offsets o ORDER BY id";
    let before: Vec<String> = sqlx::query_scalar(snapshot).fetch_all(&pool).await.unwrap();

    revert_after(&pool, BEFORE_REVERSAL).await;

    let mut conn = pool.acquire().await.unwrap();
    let down: Vec<String> = sqlx::query_scalar(snapshot)
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    assert_eq!(down, before);
    assert!(!has_reason_code(&mut conn).await);
    for name in QA_CHECKS {
        let (_, validated) = definition(&mut conn, name).await.unwrap();
        assert!(validated, "{name}");
    }
    assert!(
        definition(&mut conn, "offsets_reason_code_check")
            .await
            .is_none()
    );
    drop(conn);
    reapply_after(&pool, BEFORE_REVERSAL).await;
    let up: Vec<String> = sqlx::query_scalar(snapshot).fetch_all(&pool).await.unwrap();
    assert_eq!(up, before);
    let codes: Vec<Option<String>> = sqlx::query_scalar("SELECT reason_code FROM finance.offsets")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(codes.iter().all(Option::is_none));
}

#[sqlx::test(migrations = false)]
async fn every_check_is_validated_after_the_up_and_the_guard_knows_the_reversal(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE_UNDONE).await;
    let mut conn = pool.acquire().await.unwrap();

    for name in QA_CHECKS.into_iter().chain([
        "offsets_reason_code_check",
        "offsets_not_charged_reason_check",
    ]) {
        let (_, validated) = definition(&mut conn, name).await.unwrap();
        assert!(validated, "{name}");
    }
    assert_eq!(
        definition(&mut conn, "offsets_reason_code_check")
            .await
            .unwrap()
            .0,
        REASON_CODE_CHECK
    );
    let mut expected = LIVE_PURPOSES.to_vec();
    expected.push("reversal");
    expected.sort_unstable();
    assert_eq!(purposes(&mut conn).await, expected);
    assert_eq!(guard_md5(&mut conn).await.unwrap(), REVERSAL_MD5);
    run(&mut conn, GUARD).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn after_the_down_the_guard_is_todays_and_every_earlier_down_still_runs(pool: PgPool) {
    before_reversal(&pool).await;
    let mut conn = pool.acquire().await.unwrap();

    assert_eq!(guard_md5(&mut conn).await.unwrap(), LIVE_MD5);
    let start = REFUNDS_UP.find("CREATE OR REPLACE FUNCTION").unwrap();
    let end = REFUNDS_UP.find("$fn$;").unwrap() + "$fn$;".len();
    assert!(ADD_DOWN.contains(&REFUNDS_UP[start..end]));
    assert_eq!(
        definition(&mut conn, "offsets_purpose_check")
            .await
            .unwrap()
            .0,
        LIVE_PURPOSE_CHECK
    );
    drop(conn);
    reapply_after(&pool, BEFORE_REVERSAL).await;
    revert_after(&pool, BEFORE_N1A).await;

    let mut conn = pool.acquire().await.unwrap();
    assert!(guard_md5(&mut conn).await.is_none());
    for name in QA_CHECKS {
        assert!(definition(&mut conn, name).await.is_none(), "{name}");
    }
    let purpose: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_attribute
                         WHERE attrelid = 'finance.offsets'::regclass AND attname = 'purpose'
                           AND NOT attisdropped)",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert!(!purpose);
}

#[sqlx::test(migrations = false)]
async fn the_purpose_shape_after_the_up_deparses_to_the_second_accepted_text(pool: PgPool) {
    migrate(&pool).await;
    let mut conn = pool.acquire().await.unwrap();

    let (shape, validated) = definition(&mut conn, "offsets_purpose_shape")
        .await
        .unwrap();

    assert_eq!(shape, SHAPE_V2);
    assert!(validated);
    assert!(REFUNDS_UP.contains(SHAPE_V2));
}

#[sqlx::test(migrations = false)]
async fn the_guard_parses_the_reason_codes_as_a_set_from_the_catalog_text(pool: PgPool) {
    migrate(&pool).await;
    let accepted = [
        "CHECK (reason_code IS NULL OR (purpose = 'reversal' AND reason_code IN ('fixation_released', 'remainder_repriced', 'buyer_changed', 'sale_canceled', 'allocation_ended', 'ticket_reversed')))".to_string(),
        format!("CHECK (reason_code IS NULL OR (purpose = 'reversal' AND reason_code IN ('contract_changed', {BASE_CODES}, 'commission_reversed', 'grain_debt_charge_reversed')))"),
    ];
    for check in accepted {
        let mut tx = pool.begin().await.unwrap();
        run(&mut tx, &replace_reason_codes(&check)).await.unwrap();

        run(&mut tx, GUARD)
            .await
            .unwrap_or_else(|error| panic!("{check}: {error}"));
    }
    let refused = [
        (
            "repeats",
            format!("CHECK (reason_code IS NULL OR (purpose = 'reversal' AND reason_code IN ({BASE_CODES}, 'ticket_reversed')))"),
        ),
        (
            "unknown reason code",
            format!("CHECK (reason_code IS NULL OR (purpose = 'reversal' AND reason_code IN ({BASE_CODES}, 'waiver_reversed')))"),
        ),
        (
            "unknown reason code",
            "CHECK (reason_code IS NULL OR (purpose = 'reversal' AND reason_code IN ('ticket_reversed', 'allocation_ended', 'sale_canceled', 'buyer_changed', 'remainder_repriced')))".to_string(),
        ),
        (
            "offsets_reason_code_check",
            "CHECK (reason_code IS NULL OR (purpose = 'reversal' AND reason_code::varchar IN ('ticket_reversed'::varchar, 'allocation_ended'::varchar, 'sale_canceled'::varchar, 'buyer_changed'::varchar, 'remainder_repriced'::varchar, 'fixation_released'::varchar)))".to_string(),
        ),
        (
            "unknown text",
            format!("CHECK (reason_code IS NULL OR reason_code IN ({BASE_CODES}))"),
        ),
        (
            "unknown text",
            format!("CHECK (reason_code IS NULL OR (purpose = 'reversal' AND reason_code IN ({BASE_CODES}) AND reason IS NOT NULL))"),
        ),
    ];
    for (expected, check) in refused {
        let mut tx = pool.begin().await.unwrap();
        run(&mut tx, &replace_reason_codes(&check)).await.unwrap();

        let error = run(&mut tx, GUARD).await.unwrap_err();

        assert!(error.contains(expected), "{check}: {error}");
        assert!(error.contains("CHECK ("), "{check}: {error}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_guard_refuses_an_element_without_its_text_cast(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        &replace_reason_codes(&format!(
            "CHECK (reason_code IS NULL OR (purpose = 'reversal' AND reason_code = ANY (ARRAY[{BASE_CODES}, NULL])))"
        )),
    )
    .await
    .unwrap();

    let error = run(&mut tx, GUARD).await.unwrap_err();

    assert!(error.contains("unknown element NULL"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn the_guard_refuses_a_reason_code_column_without_its_check(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        "ALTER TABLE finance.offsets DROP CONSTRAINT offsets_reason_code_check",
    )
    .await
    .unwrap();

    let error = run(&mut tx, GUARD).await.unwrap_err();

    assert!(
        error.contains("reason_code exists but offsets_reason_code_check is missing"),
        "{error}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_up_refuses_a_guard_it_does_not_know_and_changes_nothing(pool: PgPool) {
    before_reversal(&pool).await;
    let start = REFUNDS_UP.find("CREATE OR REPLACE FUNCTION").unwrap();
    let end = REFUNDS_UP.find("$fn$;").unwrap() + "$fn$;".len();
    let other = REFUNDS_UP[start..end].replace("  item record;", "  item  record;");
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &other).await.unwrap();

    let error = run(&mut tx, ADD_UP).await.unwrap_err();

    assert!(
        error.contains("is not the version of 20261226100600"),
        "{error}"
    );
    drop(tx);
    let mut conn = pool.acquire().await.unwrap();
    assert!(!has_reason_code(&mut conn).await);
    assert_eq!(guard_md5(&mut conn).await.unwrap(), LIVE_MD5);
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_a_guard_it_does_not_know(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE_UNDONE).await;
    let start = ADD_UP.find("CREATE OR REPLACE FUNCTION").unwrap();
    let end = ADD_UP.find("$fn$;").unwrap() + "$fn$;".len();
    let other = ADD_UP[start..end].replace("  item record;", "  item  record;");
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &other).await.unwrap();

    let error = one_zero_a_down(&mut tx).await.unwrap_err();

    assert!(
        error.contains("is not the version of 20270108130000"),
        "{error}"
    );
}

#[test]
fn the_up_locks_before_the_guard_and_proves_after_the_column_before_any_check() {
    let at = |text: &str| {
        ADD_UP
            .find(text)
            .unwrap_or_else(|| panic!("missing {text}"))
    };

    assert!(at("SET LOCAL lock_timeout") < at("LOCK TABLE finance.offsets"));
    assert!(at("LOCK TABLE finance.offsets") < at(GUARD));
    assert!(at(GUARD) < at("is not the version of 20261226100600"));
    assert!(at("is not the version of 20261226100600") < at("ADD COLUMN reason_code"));
    assert!(at("ADD COLUMN reason_code") < at("IS NOT TRUE"));
    assert!(at("IS NOT TRUE") < at("DROP CONSTRAINT offsets_purpose_check"));
    assert!(
        at("DROP CONSTRAINT offsets_purpose_check")
            < at("ADD CONSTRAINT offsets_reason_code_check")
    );
    assert!(at("ADD CONSTRAINT offsets_reason_code_check") < at("CREATE OR REPLACE FUNCTION"));
    assert_eq!(ADD_UP.matches(GUARD).count(), 2);
    assert!(ADD_UP.rfind(GUARD).unwrap() < at("CREATE FUNCTION finance.guard_reversal"));
}

#[test]
fn the_down_restores_the_checks_validated_before_dropping_the_column_and_the_guard_last() {
    let at = |text: &str| {
        ADD_DOWN
            .find(text)
            .unwrap_or_else(|| panic!("missing {text}"))
    };

    for added_not_valid in [") NOT VALID", "NOT VALID;", "NOT VALID'"] {
        assert!(!ADD_DOWN.contains(added_not_valid), "{added_not_valid}");
    }
    assert!(ADD_DOWN.contains("regexp_replace(def, ' NOT VALID$', '')"));
    assert!(at("LOCK TABLE finance.offsets") < at(GUARD));
    assert!(at(GUARD) < at("DROP TRIGGER"));
    assert!(at("DROP TRIGGER") < at("ADD CONSTRAINT offsets_purpose_check"));
    assert!(
        at("ADD CONSTRAINT offsets_purpose_shape")
            < at("DROP CONSTRAINT offsets_reason_code_check;")
    );
    assert!(at("DROP CONSTRAINT offsets_reason_code_check;") < at("DROP COLUMN reason_code"));
    assert!(at("DROP COLUMN reason_code") < at("is not the version of 20270108130000"));
    assert!(at("is not the version of 20270108130000") < at("CREATE OR REPLACE FUNCTION"));
    assert!(ADD_DOWN.rfind(GUARD).unwrap() > at("CREATE OR REPLACE FUNCTION"));
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_while_a_reversal_or_a_later_reason_code_exists(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE_UNDONE).await;
    let kit = Kit::new();
    let mut tx = pool.begin().await.unwrap();
    insert_reversal(&mut tx, kit.company_id, 500).await.unwrap();

    let error = one_zero_a_down(&mut tx).await.unwrap_err();

    assert!(error.contains("the down would lose them"), "{error}");
    drop(tx);
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        &rebuild_reason_codes("'grain_debt_charge_reversed'", "''", true),
    )
    .await
    .unwrap();

    let error = one_zero_a_down(&mut tx).await.unwrap_err();

    assert!(
        error.contains("take back the later reason codes first"),
        "{error}"
    );
}

#[sqlx::test(migrations = false)]
async fn every_order_of_n1a_n2a_1_0a_1_b1_and_g3b_runs_up_and_down_with_the_guard(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE_PAIRS).await;
    let before = purposes(&mut pool.acquire().await.unwrap()).await;
    assert!(
        !before
            .iter()
            .any(|purpose| purpose == "intercompany_not_charged")
    );
    let steps = steps();
    let (one_zero_a, g3b) = (0, 3);
    let orders = permutations(&[0, 1, 2, 3]);
    let ups: Vec<&Vec<usize>> = orders
        .iter()
        .filter(|order| position(order, one_zero_a) < position(order, g3b))
        .collect();
    let downs: Vec<&Vec<usize>> = orders
        .iter()
        .filter(|order| position(order, g3b) < position(order, one_zero_a))
        .collect();

    for up in &ups {
        for down in &downs {
            let mut tx = pool.begin().await.unwrap();
            for index in up.iter() {
                run(&mut tx, &steps[*index].up)
                    .await
                    .unwrap_or_else(|error| {
                        panic!("{} up, ups {up:?}: {error}", steps[*index].name)
                    });
                run(&mut tx, GUARD).await.unwrap();
            }
            let codes: String = sqlx::query_scalar(
                "SELECT pg_get_constraintdef(oid) FROM pg_constraint
                 WHERE conrelid = 'finance.offsets'::regclass
                   AND conname = 'offsets_reason_code_check'",
            )
            .fetch_one(&mut *tx)
            .await
            .unwrap();
            assert!(codes.contains("grain_debt_charge_reversed"), "{codes}");
            for index in down.iter() {
                run(&mut tx, &steps[*index].down)
                    .await
                    .unwrap_or_else(|error| {
                        panic!(
                            "{} down, ups {up:?}, downs {down:?}: {error}",
                            steps[*index].name
                        )
                    });
                if *index != one_zero_a {
                    run(&mut tx, GUARD).await.unwrap();
                }
            }
            assert_eq!(purposes(&mut tx).await, before);
            assert!(!has_reason_code(&mut tx).await);
            assert_eq!(guard_md5(&mut tx).await.unwrap(), LIVE_MD5);
            for name in QA_CHECKS {
                assert!(definition(&mut tx, name).await.is_some(), "{name}");
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_shape_refuses_a_reversal_that_is_removed_reversed_or_on_a_part_without_its_sale(
    pool: PgPool,
) {
    migrate(&pool).await;
    let base = "INSERT INTO finance.offsets
                  (id, company_id, amount, settled_on, created_at, purpose, reason, reason_code";
    let cases = [
        (
            "offsets_purpose_shape",
            format!(
                "{base}, allocation_id) VALUES (gen_random_uuid(), gen_random_uuid(), 500, '2026-12-16', now(), 'reversal', 'Parte encerrada', 'allocation_ended', gen_random_uuid())"
            ),
        ),
        (
            "offsets_purpose_shape",
            format!(
                "{base}, deleted_at, reversed_by, reversal_reason) VALUES (gen_random_uuid(), gen_random_uuid(), 500, '2026-12-16', now(), 'reversal', 'Venda cancelada', 'sale_canceled', now(), gen_random_uuid(), 'Desfeito por engano')"
            ),
        ),
        (
            "offsets_purpose_shape",
            format!(
                "{base}) VALUES (gen_random_uuid(), gen_random_uuid(), 500, '2026-12-16', now(), 'reversal', 'Venda cancelada', NULL)"
            ),
        ),
        (
            "offsets_reason_code_check",
            format!(
                "{base}) VALUES (gen_random_uuid(), gen_random_uuid(), 500, '2026-12-16', now(), 'reversal', 'Venda cancelada', 'waiver_reversed')"
            ),
        ),
        (
            "offsets_reason_code_check",
            format!(
                "{base}, created_by) VALUES (gen_random_uuid(), gen_random_uuid(), 500, '2026-12-16', now(), 'not_charged', 'Cliente quitou por fora', 'sale_canceled', gen_random_uuid())"
            ),
        ),
    ];
    for (constraint, insert) in cases {
        let mut tx = pool.begin().await.unwrap();

        let error = run(&mut tx, &insert).await.unwrap_err();

        assert!(error.contains(constraint), "{insert}: {error}");
    }
    let mut tx = pool.begin().await.unwrap();
    insert_reversal(&mut tx, Uuid::now_v7(), 500).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_stored_reversal_decodes_with_its_purpose(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let (offset, _) = committed_reversal(&pool, &kit, &title).await;

    let found = pg_repositories(&pool)
        .settlements
        .offset(kit.company_id, offset)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(found.purpose(), OffsetPurpose::Reversal);
    assert_eq!(found.contract_id(), None);
}

#[sqlx::test(migrations = false)]
async fn a_reversal_is_never_updated_even_inside_the_purge(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let (offset, settlement) = committed_reversal(&pool, &kit, &title).await;

    for (purge, statement) in [
        (
            false,
            format!("UPDATE finance.offsets SET settled_on = settled_on WHERE id = '{offset}'"),
        ),
        (
            true,
            format!("UPDATE finance.offsets SET settled_on = settled_on WHERE id = '{offset}'"),
        ),
        (
            false,
            format!("UPDATE finance.settlements SET deleted_at = now() WHERE id = '{settlement}'"),
        ),
        (
            true,
            format!("UPDATE finance.settlements SET deleted_at = now() WHERE id = '{settlement}'"),
        ),
    ] {
        let mut tx = pool.begin().await.unwrap();
        if purge {
            run(&mut tx, &purging(kit.company_id)).await.unwrap();
        }

        let error = run(&mut tx, &statement).await.unwrap_err();

        assert!(
            error.contains("UPDATE of a reversal is not allowed"),
            "{statement}: {error}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_reversal_is_deleted_only_by_the_purge_of_its_company_in_its_transaction(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let (offset, settlement) = committed_reversal(&pool, &kit, &title).await;
    let delete = format!(
        "DELETE FROM finance.settlements WHERE id = '{settlement}';
         DELETE FROM finance.offsets WHERE id = '{offset}';"
    );
    let company = kit.company_id;
    let refused = [
        String::new(),
        purging(Uuid::now_v7()),
        format!("SELECT set_config('finance.purging_company', '{company}', false)"),
        format!(
            "SELECT set_config('finance.purging_company', '{company}:' || (txid_current() - 1), true)"
        ),
    ];
    for setting in refused {
        let mut tx = pool.begin().await.unwrap();
        if !setting.is_empty() {
            run(&mut tx, &setting).await.unwrap();
        }

        let error = run(&mut tx, &delete).await.unwrap_err();

        assert!(
            error.contains("DELETE of a reversal is not allowed"),
            "{setting}: {error}"
        );
    }
    let mut session = pool.acquire().await.unwrap();
    run(
        &mut session,
        &format!(
            "SELECT set_config('finance.purging_company', '{company}:' || txid_current(), false)"
        ),
    )
    .await
    .unwrap();
    let error = run(&mut session, &delete).await.unwrap_err();
    assert!(
        error.contains("DELETE of a reversal is not allowed"),
        "{error}"
    );
    drop(session);

    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &purging(company)).await.unwrap();
    run(&mut tx, &delete).await.unwrap();
    tx.commit().await.unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.offsets WHERE id = $1")
        .bind(offset)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_deletes_its_reversals_and_keeps_another_companys(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let other = Kit::new();
    let title_a = title(&pool, &kit).await;
    let title_b = title(&pool, &other).await;
    let (offset, _) = committed_reversal(&pool, &kit, &title_a).await;
    let (kept, _) = committed_reversal(&pool, &other, &title_b).await;

    let purged = PgCompanyDataRepository::new(pool.clone())
        .purge(
            kit.company_id,
            &ActionPerformed::new(
                &Caller::system(None),
                "finance.company.purge",
                "company",
                kit.company_id,
            ),
            &InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "finance.CompanyPurged",
            },
        )
        .await
        .unwrap();

    assert!(purged);
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM finance.offsets ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(!ids.contains(&offset));
    assert!(ids.contains(&kept));
    let setting: Option<String> =
        sqlx::query_scalar("SELECT current_setting('finance.purging_company', true)")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(setting.unwrap_or_default().is_empty());
}

#[sqlx::test(migrations = false)]
async fn truncating_offsets_or_settlements_is_refused(pool: PgPool) {
    migrate(&pool).await;

    for table in ["finance.settlements CASCADE", "finance.offsets CASCADE"] {
        let mut tx = pool.begin().await.unwrap();

        let error = run(&mut tx, &format!("TRUNCATE {table}"))
            .await
            .unwrap_err();

        assert!(
            error.contains("TRUNCATE is not allowed"),
            "{table}: {error}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_settlement_of_another_purpose_is_still_soft_deleted(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let mut tx = pool.begin().await.unwrap();
    let offset = Uuid::now_v7();
    run(
        &mut tx,
        &format!(
            "INSERT INTO finance.offsets
               (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
             VALUES ('{offset}', '{}', 300, '2026-12-16', now(), 'not_charged',
                     'Cliente quitou por fora', '{}')",
            kit.company_id, kit.company_id
        ),
    )
    .await
    .unwrap();
    let settlement = insert_settlement(&mut tx, kit.company_id, title.id(), offset, 300)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        &format!("UPDATE finance.settlements SET deleted_at = now() WHERE id = '{settlement}'"),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_reversal_whose_settlements_do_not_add_up_is_refused_at_commit(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let mut tx = pool.begin().await.unwrap();
    let offset = insert_reversal(&mut tx, kit.company_id, 500).await.unwrap();
    insert_settlement(&mut tx, kit.company_id, title.id(), offset, 400)
        .await
        .unwrap();

    let error = tx.commit().await.unwrap_err().to_string();

    assert!(error.contains("settles 400 instead of 500"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn a_settlement_added_to_an_existing_reversal_is_refused_at_commit(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let (offset, _) = committed_reversal(&pool, &kit, &title).await;
    let mut tx = pool.begin().await.unwrap();
    insert_settlement(&mut tx, kit.company_id, title.id(), offset, 100)
        .await
        .unwrap();

    let error = tx.commit().await.unwrap_err().to_string();

    assert!(error.contains("settles 600 instead of 500"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn a_reversal_without_settlements_is_refused_at_commit(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let mut tx = pool.begin().await.unwrap();
    insert_reversal(&mut tx, kit.company_id, 500).await.unwrap();

    let error = tx.commit().await.unwrap_err().to_string();

    assert!(error.contains("settles 0 instead of 500"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn a_barter_settlement_moved_onto_a_reversal_is_refused_at_commit(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let contract_id = contract(&pool, &kit).await;
    let sale_id = sale(&pool, &kit).await;
    let barter_id = barter(&pool, &kit, contract_id, sale_id, false).await;
    let mut tx = pool.begin().await.unwrap();
    let moved = insert_settlement(&mut tx, kit.company_id, title.id(), barter_id, 300)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (reversal, _) = committed_reversal(&pool, &kit, &title).await;
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        &format!("UPDATE finance.settlements SET offset_id = '{reversal}' WHERE id = '{moved}'"),
    )
    .await
    .unwrap();

    let error = tx.commit().await.unwrap_err().to_string();

    assert!(error.contains("settles 800 instead of 500"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn an_offset_is_never_turned_into_a_reversal(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let mut tx = pool.begin().await.unwrap();
    let offset = Uuid::now_v7();
    run(
        &mut tx,
        &format!(
            "INSERT INTO finance.offsets
               (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
             VALUES ('{offset}', '{company}', 300, '2026-12-16', now(), 'not_charged',
                     'Cliente quitou por fora', '{company}')",
            company = kit.company_id
        ),
    )
    .await
    .unwrap();
    insert_settlement(&mut tx, kit.company_id, title.id(), offset, 300)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap();

    let error = run(
        &mut tx,
        &format!(
            "UPDATE finance.offsets
             SET purpose = 'reversal', reason_code = 'sale_canceled', created_by = NULL
             WHERE id = '{offset}'"
        ),
    )
    .await
    .unwrap_err();

    assert!(error.contains("never changes"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn a_settlement_of_another_company_on_a_reversal_is_refused_at_commit(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let mut tx = pool.begin().await.unwrap();
    let offset = insert_reversal(&mut tx, kit.company_id, 900).await.unwrap();
    insert_settlement(&mut tx, kit.company_id, title.id(), offset, 600)
        .await
        .unwrap();
    insert_settlement(&mut tx, Uuid::now_v7(), title.id(), offset, 300)
        .await
        .unwrap();

    let error = tx.commit().await.unwrap_err().to_string();

    assert!(error.contains("a settlement of another company"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn a_reversal_of_an_undone_operation_is_stored_and_holds_the_down(pool: PgPool) {
    migrate(&pool).await;
    let title = title(&pool, &Kit::new()).await;
    revert_after(&pool, BEFORE_UNDONE).await;
    let undone: Vec<&str> = ReversalReason::ALL
        .iter()
        .map(|reason| reason.as_str())
        .filter(|code| {
            !BASE_CODES.contains(code)
                && !["not_charged", "contract_reopened", "withholding_left_month"].contains(code)
        })
        .collect();
    assert_eq!(undone.len(), 7);
    let reverse = |code: &str| {
        format!(
            "WITH reversal AS (
               INSERT INTO finance.offsets
                 (id, company_id, amount, settled_on, created_at, purpose, reason, reason_code)
               SELECT gen_random_uuid(), company_id, 1, '2026-12-16', now(), 'reversal',
                      'Operação desfeita', '{code}'
                 FROM finance.titles WHERE id = '{}'
               RETURNING id)
             SELECT count(*) FROM reversal",
            title.id()
        )
    };
    for code in &undone {
        let mut tx = pool.begin().await.unwrap();
        let refused = run(&mut tx, &reverse(code)).await.unwrap_err();
        assert!(
            refused.contains("offsets_reason_code_check"),
            "{code}: {refused}"
        );
    }

    reapply_after(&pool, BEFORE_UNDONE).await;

    for code in &undone {
        let mut tx = pool.begin().await.unwrap();
        run(&mut tx, &reverse(code)).await.unwrap();
        run(&mut tx, GUARD).await.unwrap();
        let error = run(&mut tx, UNDONE_DOWN).await.unwrap_err();
        assert!(error.contains("would lose their reason"), "{error}");
    }
    let (_, validated) = definition(
        &mut pool.acquire().await.unwrap(),
        "offsets_reason_code_check",
    )
    .await
    .unwrap();
    assert!(validated);
}

#[sqlx::test(migrations = false)]
async fn the_reversal_of_a_reopened_contracts_charge_is_stored_and_holds_the_down(pool: PgPool) {
    migrate(&pool).await;
    let title = title(&pool, &Kit::new()).await;
    let latest = guard_md5(&mut pool.acquire().await.unwrap()).await;
    revert_after(&pool, BEFORE_REOPENED).await;
    let before = guard_md5(&mut pool.acquire().await.unwrap()).await;
    assert_ne!(before, latest);
    let reverse = format!(
        "INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, reason_code)
         SELECT gen_random_uuid(), company_id, 1, '2026-12-16', now(), 'reversal',
                'Contrato reaberto', 'contract_reopened'
           FROM finance.titles WHERE id = '{}'",
        title.id()
    );
    let mut tx = pool.begin().await.unwrap();
    let refused = run(&mut tx, &reverse).await.unwrap_err();
    assert!(refused.contains("offsets_reason_code_check"), "{refused}");
    drop(tx);

    reapply_after(&pool, BEFORE_REOPENED).await;

    assert_eq!(guard_md5(&mut pool.acquire().await.unwrap()).await, latest);
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &reverse).await.unwrap();
    run(&mut tx, GUARD).await.unwrap();
    let held = run(&mut tx, REOPENED_DOWN).await.unwrap_err();
    assert!(held.contains("would lose their reason"), "{held}");
}

#[sqlx::test(migrations = false)]
async fn the_reversal_of_a_withholding_that_left_its_month_is_read_and_holds_the_down(
    pool: PgPool,
) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    revert_after(&pool, BEFORE_LEFT_MONTH).await;
    let offset = Uuid::now_v7();
    let reverse = format!(
        "INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, reason_code)
         VALUES ('{offset}', '{}', 500, '2026-12-16', now(), 'reversal',
                 'Retenção saiu do mês: compra desfeita', 'withholding_left_month')",
        kit.company_id
    );
    let mut tx = pool.begin().await.unwrap();
    let refused = run(&mut tx, &reverse).await.unwrap_err();
    assert!(refused.contains("offsets_reason_code_check"), "{refused}");
    drop(tx);

    reapply_after(&pool, BEFORE_LEFT_MONTH).await;

    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &reverse).await.unwrap();
    insert_settlement(&mut tx, kit.company_id, title.id(), offset, 500)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let read = pg_repositories(&pool)
        .settlements
        .offset(kit.company_id, offset)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        read.reason_code(),
        Some(ReversalReason::WithholdingLeftMonth)
    );
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, GUARD).await.unwrap();
    let held = run(&mut tx, LEFT_MONTH_DOWN).await.unwrap_err();
    assert!(held.contains("would lose their reason"), "{held}");
}

#[sqlx::test(migrations = false)]
async fn the_long_reasons_come_off_the_guard_before_the_earlier_downs(pool: PgPool) {
    migrate(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    let wide = guard_md5(&mut conn).await;
    run(&mut conn, GUARD).await.unwrap();

    revert_after(&pool, BEFORE_LONG_TEXTS).await;
    assert_ne!(guard_md5(&mut conn).await, wide);
    run(&mut conn, GUARD).await.unwrap();
    reapply_after(&pool, BEFORE_LONG_TEXTS).await;
    revert_after(&pool, BEFORE_UNDONE).await;
    assert_eq!(guard_md5(&mut conn).await.unwrap(), REVERSAL_MD5);

    reapply_after(&pool, BEFORE_UNDONE).await;
    assert_eq!(guard_md5(&mut conn).await, wide);
    run(&mut conn, GUARD).await.unwrap();
}
