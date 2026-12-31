use shared_kernel::Caller;
use shared_kernel::events::ActionPerformed;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::{migrate as migrate_all, reapply_after, revert_after};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::offset_reason::{
    NOT_CHARGED_REASON, REVERSAL_REASON, SAMPLES,
};
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

const BEFORE_N1A: &str = "20261211120100";
const BEFORE_CARD_LABELS: &str = "20261226100300";
const BEFORE_REVERSAL: &str = "20270108120100";
const GENERALIZE_UP: &str =
    include_str!("../../../migrations/20261215100000_generalize_offsets.up.sql");
const GENERALIZE_DOWN: &str =
    include_str!("../../../migrations/20261215100000_generalize_offsets.down.sql");
const VALIDATE_UP: &str =
    include_str!("../../../migrations/20261215100100_validate_offsets.up.sql");
const VALIDATE_DOWN: &str =
    include_str!("../../../migrations/20261215100100_validate_offsets.down.sql");
const REASON_UP: &str =
    include_str!("../../../migrations/20261215100200_add_offsets_not_charged_reason.up.sql");
const REASON_DOWN: &str =
    include_str!("../../../migrations/20261215100200_add_offsets_not_charged_reason.down.sql");
const FKEY_UP: &str =
    include_str!("../../../migrations/20261211120000_add_offsets_sale_company_fkey.up.sql");
const FKEY_DOWN: &str =
    include_str!("../../../migrations/20261211120000_add_offsets_sale_company_fkey.down.sql");
const FKEY_VALIDATE: &str =
    include_str!("../../../migrations/20261211120100_validate_offsets_sale_company_fkey.up.sql");

const N1A_PURPOSES: [&str; 4] = ["barter", "creditor_forgave", "encontro", "not_charged"];
const N1A_CHECKS: [&str; 6] = [
    "offsets_not_charged_reason_check",
    "offsets_purpose_check",
    "offsets_purpose_shape",
    "offsets_reason_check",
    "offsets_reversal_reason_check",
    "offsets_reversal_shape",
];
const PURPOSE_CHECK: &str = "CHECK ((purpose = ANY (ARRAY['barter'::text, 'encontro'::text, 'not_charged'::text, 'creditor_forgave'::text])))";
const QA_SHAPE: &str = "(purpose = 'barter' AND contract_id IS NOT NULL AND sale_id IS NOT NULL)
  OR (purpose <> 'barter' AND contract_id IS NULL AND sale_id IS NULL AND allocation_id IS NULL
      AND reason IS NOT NULL AND created_by IS NOT NULL)";
const REVERSAL_BRANCH: &str = "(purpose = 'reversal' AND contract_id IS NULL AND reason IS NOT NULL
      AND reason_code IS NOT NULL AND (allocation_id IS NULL OR sale_id IS NOT NULL)
      AND deleted_at IS NULL AND reversed_by IS NULL AND reversal_reason IS NULL)";
const GUARD: &str = "SELECT finance.assert_offsets_checks_known();";

pub(super) struct Later {
    pub(super) name: &'static str,
    pub(super) purpose: &'static str,
    pub(super) up: String,
    pub(super) down: String,
}

fn rebuild_purposes(add: &str, remove: &str) -> String {
    format!(
        "DO $$
DECLARE vals text[];
BEGIN
  SELECT array_agg(DISTINCT m[1]) INTO vals
    FROM pg_constraint c,
         regexp_matches(pg_get_constraintdef(c.oid), '''([a-z_]+)''::text', 'g') AS m
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_purpose_check';
  SELECT array_agg(DISTINCT v) INTO vals
    FROM unnest(vals || ARRAY[{add}]::text[]) AS v
   WHERE v <> ALL (ARRAY[{remove}]::text[]);
  EXECUTE format(
    'ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check,
       ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN (%s)) NOT VALID',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY v) FROM unnest(vals) AS v));
END $$;"
    )
}

pub(super) fn later_migrations() -> [Later; 3] {
    [
        Later {
            name: "R2 1-0a",
            purpose: "reversal",
            up: format!(
                "{GUARD}
ALTER TABLE finance.offsets ADD COLUMN reason_code TEXT;
{}
ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_shape,
  ADD CONSTRAINT offsets_purpose_shape CHECK ({QA_SHAPE} OR {REVERSAL_BRANCH}) NOT VALID;
{GUARD}",
                rebuild_purposes("'reversal'", "")
            ),
            down: format!(
                "{GUARD}
ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_shape,
  ADD CONSTRAINT offsets_purpose_shape CHECK ({QA_SHAPE}) NOT VALID;
ALTER TABLE finance.offsets DROP COLUMN reason_code;
{}
{GUARD}",
                rebuild_purposes("", "'reversal'")
            ),
        },
        Later {
            name: "ADR 0043 1-B1",
            purpose: "transaction_link",
            up: format!(
                "{GUARD}\n{}\n{GUARD}",
                rebuild_purposes("'transaction_link'", "")
            ),
            down: format!(
                "{GUARD}\n{}\n{GUARD}",
                rebuild_purposes("", "'transaction_link'")
            ),
        },
        Later {
            name: "N2a",
            purpose: "intercompany_not_charged",
            up: format!(
                "{GUARD}
ALTER TABLE finance.offsets ADD COLUMN intercompany_settlement_id UUID;
{}
ALTER TABLE finance.offsets ADD CONSTRAINT offsets_intercompany_shape
  CHECK ((intercompany_settlement_id IS NOT NULL)
         = (purpose IN ('intercompany_offset', 'intercompany_not_charged'))) NOT VALID;
ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_intercompany_shape;
{GUARD}",
                rebuild_purposes("'intercompany_not_charged'", "")
            ),
            down: format!(
                "{GUARD}
ALTER TABLE finance.offsets DROP CONSTRAINT offsets_intercompany_shape;
ALTER TABLE finance.offsets DROP COLUMN intercompany_settlement_id;
{}
{GUARD}",
                rebuild_purposes("", "'intercompany_not_charged'")
            ),
        },
    ]
}

const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

fn ch(code: u32) -> char {
    char::from_u32(code).unwrap()
}

async fn run(conn: &mut PgConnection, sql: &str) -> Result<(), String> {
    sqlx::raw_sql(AssertSqlSafe(sql.to_string()))
        .execute(&mut *conn)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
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

async fn migrate(pool: &PgPool) {
    migrate_all(pool).await;
    revert_after(pool, BEFORE_REVERSAL).await;
}

async fn n1a_down(conn: &mut PgConnection) -> Result<(), String> {
    run(conn, REASON_DOWN).await?;
    run(conn, VALIDATE_DOWN).await?;
    run(conn, GENERALIZE_DOWN).await
}

async fn n1a_up(conn: &mut PgConnection) -> Result<(), String> {
    run(conn, GENERALIZE_UP).await?;
    run(conn, VALIDATE_UP).await?;
    run(conn, REASON_UP).await
}

pub(super) async fn contract(pool: &PgPool, kit: &Kit) -> Uuid {
    let contract = Contract::new(
        kit.company_id,
        ContractTerms {
            kind: ContractKind::Sale,
            partner_id: kit.buyer,
            product_id: kit.soybean.id,
            harvest_id: kit.harvest.id,
            quantity: Some(sacks(100)),
            agreed_value: None,
            pricing: Pricing::ToBeFixed,
            premium: None,
            payment_modality: PaymentModality::OnFixation,
            payment_term_days: Some(0),
            payment_due_on: None,
            delivery_from: date("2026-01-01"),
            delivery_until: date("2026-06-30"),
            notes: None,
        },
    )
    .unwrap();
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "contract",
        contract.id(),
    ));
    changes.contracts.push(Stored::New(contract.clone()));
    assert!(
        pg_repositories(pool)
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );
    contract.id()
}

pub(super) async fn sale(pool: &PgPool, kit: &Kit) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.sales
           (id, company_id, movement_id, movement_kind, buyer_id, product_id, quantity,
            sold_on, occurred_at, harvest_id, status, created_at)
         VALUES ($1, $2, $3, 'exit', $4, $5, $6, '2026-03-20', now(), $7, 'pending', now())",
    )
    .bind(id)
    .bind(kit.company_id)
    .bind(Uuid::now_v7())
    .bind(kit.buyer)
    .bind(kit.soybean.id)
    .bind(sacks(10))
    .bind(kit.harvest.id)
    .execute(pool)
    .await
    .unwrap();
    id
}

pub(super) async fn barter(
    pool: &PgPool,
    kit: &Kit,
    contract_id: Uuid,
    sale_id: Uuid,
    removed: bool,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.offsets
           (id, company_id, contract_id, sale_id, amount, settled_on, created_at, deleted_at)
         VALUES ($1, $2, $3, $4, 12345, '2026-03-20', now(), CASE WHEN $5 THEN now() END)",
    )
    .bind(id)
    .bind(kit.company_id)
    .bind(contract_id)
    .bind(sale_id)
    .bind(removed)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn not_charged(
    conn: &mut PgConnection,
    purpose: &str,
    reason: &str,
    reversal_reason: Option<&str>,
) -> Result<Uuid, Option<String>> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, created_by,
            deleted_at, reversed_by, reversal_reason)
         VALUES ($1, $2, 500, '2026-12-14', now(), $3, $4, $2,
                 CASE WHEN $5::text IS NULL THEN NULL ELSE now() END,
                 CASE WHEN $5::text IS NULL THEN NULL ELSE $2 END, $5)",
    )
    .bind(id)
    .bind(Uuid::now_v7())
    .bind(purpose)
    .bind(reason)
    .bind(reversal_reason)
    .execute(&mut *conn)
    .await
    .map(|_| id)
    .map_err(|error| {
        error
            .as_database_error()
            .and_then(|error| error.constraint())
            .map(str::to_string)
    })
}

async fn refused(pool: &PgPool, purpose: &str, reason: &str, reversal: Option<&str>) -> String {
    let mut tx = pool.begin().await.unwrap();
    not_charged(&mut tx, purpose, reason, reversal)
        .await
        .unwrap_err()
        .unwrap_or_default()
}

async fn accepted(pool: &PgPool, purpose: &str, reason: &str, reversal: Option<&str>) -> bool {
    let mut tx = pool.begin().await.unwrap();
    not_charged(&mut tx, purpose, reason, reversal)
        .await
        .is_ok()
}

#[sqlx::test(migrations = false)]
async fn every_existing_offset_reads_barter_and_keeps_its_values(pool: PgPool) {
    migrate_all(&pool).await;
    let kit = Kit::new();
    let contract_id = contract(&pool, &kit).await;
    revert_after(&pool, BEFORE_N1A).await;
    let sale_id = sale(&pool, &kit).await;
    let live = barter(&pool, &kit, contract_id, sale_id, false).await;
    barter(&pool, &kit, contract_id, sale_id, true).await;
    let snapshot = "SELECT to_jsonb(o)::text FROM finance.offsets o ORDER BY id";
    let before: Vec<String> = sqlx::query_scalar(snapshot).fetch_all(&pool).await.unwrap();

    reapply_after(&pool, BEFORE_N1A).await;

    let after: Vec<String> = sqlx::query_scalar(
        "SELECT (to_jsonb(o) - 'purpose' - 'reason' - 'created_by' - 'reversed_by'
                  - 'reversal_reason' - 'intercompany_settlement_id' - 'reason_code'
                  - 'purchase_id')::text
         FROM finance.offsets o ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(after, before);
    let added: Vec<(String, bool)> = sqlx::query_as(
        "SELECT purpose, num_nulls(reason, created_by, reversed_by, reversal_reason) = 4
         FROM finance.offsets ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        added,
        [("barter".to_string(), true), ("barter".to_string(), true)]
    );
    let offsets = pg_repositories(&pool)
        .settlements
        .offsets_of_contract(kit.company_id, contract_id)
        .await
        .unwrap();
    assert_eq!(offsets.len(), 1);
    assert_eq!(offsets[0].id(), live);
    assert_eq!(offsets[0].purpose(), OffsetPurpose::Barter);
    assert_eq!(offsets[0].contract_id(), Some(contract_id));
    assert_eq!(offsets[0].sale_id(), Some(sale_id));
}

#[sqlx::test(migrations = false)]
async fn every_check_is_validated_and_the_guard_parses_the_catalog_text(pool: PgPool) {
    migrate_all(&pool).await;
    let unvalidated: Vec<String> = sqlx::query_scalar(
        "SELECT conname::text FROM pg_constraint
         WHERE conrelid = 'finance.offsets'::regclass AND NOT convalidated",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(unvalidated.is_empty(), "{unvalidated:?}");
    revert_after(&pool, BEFORE_CARD_LABELS).await;
    let mut conn = pool.acquire().await.unwrap();

    for name in N1A_CHECKS {
        let (_, validated) = definition(&mut conn, name).await.unwrap();
        assert!(validated, "{name}");
    }
    let (purpose_check, _) = definition(&mut conn, "offsets_purpose_check")
        .await
        .unwrap();
    assert_eq!(purpose_check, PURPOSE_CHECK);
    assert_eq!(purposes(&mut conn).await, N1A_PURPOSES);
    run(&mut conn, GUARD).await.unwrap();
    let default: String = sqlx::query_scalar(
        "SELECT pg_get_expr(adbin, adrelid) FROM pg_attrdef
         WHERE adrelid = 'finance.offsets'::regclass
           AND adnum = (SELECT attnum FROM pg_attribute
                        WHERE attrelid = 'finance.offsets'::regclass AND attname = 'purpose')",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert_eq!(default, "'barter'::text");
}

#[sqlx::test(migrations = false)]
async fn the_guard_refuses_an_unknown_text_and_names_it(pool: PgPool) {
    migrate(&pool).await;
    let changes = [
        (
            "offsets_purpose_check",
            "CHECK (purpose IN ('barter', 'encontro', 'waiver'))",
        ),
        (
            "offsets_purpose_check",
            "CHECK (purpose IN ('barter', 'not_charged'))",
        ),
        ("offsets_purpose_check", "CHECK (purpose <> 'other')"),
        (
            "offsets_reason_check",
            "CHECK (reason IS NULL OR length(reason) BETWEEN 1 AND 500)",
        ),
        (
            "offsets_reversal_reason_check",
            "CHECK (reversal_reason IS NULL OR length(reversal_reason) BETWEEN 1 AND 500)",
        ),
        (
            "offsets_purpose_shape",
            "CHECK (purpose = 'barter' OR reason IS NOT NULL)",
        ),
        (
            "offsets_reversal_shape",
            "CHECK (purpose = 'barter' OR deleted_at IS NULL)",
        ),
        (
            "offsets_not_charged_reason_check",
            "CHECK (purpose <> 'not_charged' OR length(reason) >= 1)",
        ),
    ];
    for (name, check) in changes {
        let mut tx = pool.begin().await.unwrap();
        run(
            &mut tx,
            &format!(
                "ALTER TABLE finance.offsets DROP CONSTRAINT {name},
                   ADD CONSTRAINT {name} {check} NOT VALID"
            ),
        )
        .await
        .unwrap();

        let error = run(&mut tx, GUARD).await.unwrap_err();

        assert!(error.contains("finance.offsets"), "{name}: {error}");
        assert!(error.contains("CHECK ("), "{name}: {error}");
    }
}

#[sqlx::test(migrations = false)]
async fn nc_15_the_later_offset_migrations_run_in_every_order_up_and_down(pool: PgPool) {
    migrate_all(&pool).await;
    revert_after(&pool, BEFORE_CARD_LABELS).await;
    let later = later_migrations();
    let mut all: Vec<&str> = N1A_PURPOSES.to_vec();
    all.extend(later.iter().map(|migration| migration.purpose));
    all.sort_unstable();

    for ups in ORDERS {
        for downs in ORDERS {
            let mut tx = pool.begin().await.unwrap();
            let mut expected: Vec<&str> = N1A_PURPOSES.to_vec();
            for index in ups {
                let migration = &later[index];
                run(&mut tx, &migration.up)
                    .await
                    .unwrap_or_else(|error| panic!("{} up after {ups:?}: {error}", migration.name));
                expected.push(migration.purpose);
                expected.sort_unstable();
                assert_eq!(purposes(&mut tx).await, expected);
            }
            assert_eq!(purposes(&mut tx).await, all);
            let refused = n1a_down(&mut tx).await.unwrap_err();
            assert!(refused.contains("take back the later"), "{refused}");
            drop(tx);
            let mut tx = pool.begin().await.unwrap();
            for index in ups {
                run(&mut tx, &later[index].up).await.unwrap();
            }
            for index in downs {
                let migration = &later[index];
                run(&mut tx, &migration.down).await.unwrap_or_else(|error| {
                    panic!(
                        "{} down, ups {ups:?}, downs {downs:?}: {error}",
                        migration.name
                    )
                });
                expected.retain(|purpose| *purpose != migration.purpose);
                assert_eq!(purposes(&mut tx).await, expected);
            }
            assert_eq!(purposes(&mut tx).await, N1A_PURPOSES);
            n1a_down(&mut tx).await.unwrap();
            assert!(definition(&mut tx, "offsets_purpose_check").await.is_none());
            n1a_up(&mut tx).await.unwrap();
            run(&mut tx, GUARD).await.unwrap();
            for name in N1A_CHECKS {
                assert!(definition(&mut tx, name).await.unwrap().1, "{name}");
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn nc_15_n1a_and_the_sale_company_key_run_in_either_order(pool: PgPool) {
    migrate_all(&pool).await;
    revert_after(&pool, BEFORE_CARD_LABELS).await;
    let mut conn = pool.acquire().await.unwrap();
    not_charged(&mut conn, "not_charged", "Cliente quitou por fora", None)
        .await
        .unwrap();

    run(&mut conn, FKEY_DOWN).await.unwrap();
    run(&mut conn, FKEY_UP).await.unwrap();
    run(&mut conn, FKEY_VALIDATE).await.unwrap();

    assert!(
        definition(&mut conn, "offsets_sale_company_fkey")
            .await
            .unwrap()
            .1
    );
    run(&mut conn, GUARD).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_while_an_offset_of_another_purpose_exists_and_changes_nothing(
    pool: PgPool,
) {
    migrate_all(&pool).await;
    revert_after(&pool, BEFORE_CARD_LABELS).await;
    let mut conn = pool.acquire().await.unwrap();
    not_charged(
        &mut conn,
        "creditor_forgave",
        "Credor perdoou a conta",
        None,
    )
    .await
    .unwrap();
    run(&mut conn, REASON_DOWN).await.unwrap();
    run(&mut conn, VALIDATE_DOWN).await.unwrap();

    let error = run(&mut conn, GENERALIZE_DOWN).await.unwrap_err();

    assert!(error.contains("not plain barter"), "{error}");
    assert!(
        definition(&mut conn, "offsets_purpose_check")
            .await
            .is_some()
    );
    run(&mut conn, GUARD).await.unwrap();
    run(&mut conn, REASON_UP).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_validation_refuses_an_offset_that_is_not_barter(pool: PgPool) {
    migrate_all(&pool).await;
    revert_after(&pool, BEFORE_N1A).await;
    let mut conn = pool.acquire().await.unwrap();
    run(&mut conn, GENERALIZE_UP).await.unwrap();
    not_charged(&mut conn, "encontro", "Encontro de contas", None)
        .await
        .unwrap();

    let error = run(&mut conn, VALIDATE_UP).await.unwrap_err();

    assert!(error.contains("not barter"), "{error}");
    assert!(
        !definition(&mut conn, "offsets_purpose_check")
            .await
            .unwrap()
            .1
    );
}

#[sqlx::test(migrations = false)]
async fn nc_4_a_short_reason_is_refused_by_the_check(pool: PgPool) {
    migrate(&pool).await;

    for purpose in ["not_charged", "creditor_forgave"] {
        assert_eq!(
            refused(&pool, purpose, "Nove car.", None).await,
            "offsets_not_charged_reason_check"
        );
        assert!(accepted(&pool, purpose, "Dez caract", None).await);
    }
}

#[sqlx::test(migrations = false)]
async fn nc_4_a_reason_reaching_10_only_with_unicode_padding_is_refused(pool: PgPool) {
    migrate(&pool).await;

    for padding in [0xa0, 0x2003, 0x202f, 0x3000] {
        let pad = ch(padding).to_string();
        let reason = format!("{pad}{pad}Nove car.{pad}");
        assert_eq!(reason.chars().count(), 12);
        assert_eq!(
            refused(&pool, "not_charged", &reason, None).await,
            "offsets_not_charged_reason_check",
            "U+{padding:04X}"
        );
        let inner = format!("Dez{pad}caract");
        assert!(accepted(&pool, "not_charged", &inner, None).await);
    }
    assert_eq!(
        refused(&pool, "not_charged", "   Nove car.  ", None).await,
        "offsets_not_charged_reason_check"
    );
}

#[sqlx::test(migrations = false)]
async fn nc_4_a_reason_with_a_control_character_is_refused(pool: PgPool) {
    migrate(&pool).await;

    for control in [0x0a, 0x09, 0x1b, 0x7f, 0x85] {
        let reason = format!("Motivo com{}controle", ch(control));
        assert_eq!(
            refused(&pool, "not_charged", &reason, None).await,
            "offsets_not_charged_reason_check",
            "U+{control:04X}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn nc_4_a_reason_over_200_characters_is_refused(pool: PgPool) {
    migrate(&pool).await;

    assert!(accepted(&pool, "not_charged", &"ç".repeat(200), None).await);
    assert_eq!(
        refused(&pool, "not_charged", &"ç".repeat(201), None).await,
        "offsets_reason_check"
    );
    assert_eq!(
        refused(
            &pool,
            "not_charged",
            "Cliente quitou por fora",
            Some(&"a".repeat(201))
        )
        .await,
        "offsets_reversal_reason_check"
    );
}

#[sqlx::test(migrations = false)]
async fn nc_4_the_reversal_reason_follows_the_same_rule(pool: PgPool) {
    migrate(&pool).await;
    let reason = "Cliente quitou por fora";
    let padded = format!("{}Nove car.{}", ch(0xa0), ch(0x2003));

    assert!(accepted(&pool, "not_charged", reason, Some("Lançado por engano")).await);
    for reversal in ["Nove car.", padded.as_str(), "Estorno\u{7}por erro"] {
        assert_eq!(
            refused(&pool, "not_charged", reason, Some(reversal)).await,
            "offsets_not_charged_reason_check",
            "{reversal:?}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_removed_offset_of_another_purpose_says_who_and_why(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();

    let error = run(
        &mut tx,
        "INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, created_by,
            deleted_at)
         VALUES (gen_random_uuid(), gen_random_uuid(), 500, '2026-12-14', now(), 'not_charged',
                 'Cliente quitou por fora', gen_random_uuid(), now())",
    )
    .await
    .unwrap_err();

    assert!(error.contains("offsets_reversal_shape"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn an_offset_of_another_purpose_has_no_contract_sale_or_author_missing(pool: PgPool) {
    migrate_all(&pool).await;
    let kit = Kit::new();
    let contract_id = contract(&pool, &kit).await;
    revert_after(&pool, BEFORE_REVERSAL).await;
    let rows = [
        format!(
            "(gen_random_uuid(), '{}', 500, '2026-12-14', now(), 'not_charged', 'Cliente quitou',
              gen_random_uuid(), '{contract_id}')",
            kit.company_id
        ),
        format!(
            "(gen_random_uuid(), '{}', 500, '2026-12-14', now(), 'not_charged', NULL,
              gen_random_uuid(), NULL)",
            kit.company_id
        ),
        format!(
            "(gen_random_uuid(), '{}', 500, '2026-12-14', now(), 'not_charged', 'Cliente quitou',
              NULL, NULL)",
            kit.company_id
        ),
    ];
    for row in rows {
        let mut tx = pool.begin().await.unwrap();
        let error = run(
            &mut tx,
            &format!(
                "INSERT INTO finance.offsets
                   (id, company_id, amount, settled_on, created_at, purpose, reason, created_by,
                    contract_id)
                 VALUES {row}"
            ),
        )
        .await
        .unwrap_err();
        assert!(error.contains("offsets_purpose_shape"), "{error}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_offset_of_another_purpose_decodes_without_contract_or_sale(pool: PgPool) {
    migrate_all(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    let id = not_charged(&mut conn, "not_charged", "Cliente quitou por fora", None)
        .await
        .unwrap();
    let company_id: Uuid =
        sqlx::query_scalar("SELECT company_id FROM finance.offsets WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await
            .unwrap();

    let offsets = pg_repositories(&pool)
        .settlements
        .offsets(company_id, &[id])
        .await
        .unwrap();

    assert_eq!(offsets.len(), 1);
    assert_eq!(offsets[0].purpose(), OffsetPurpose::NotCharged);
    assert_eq!(offsets[0].contract_id(), None);
    assert_eq!(offsets[0].sale_id(), None);
}

#[sqlx::test(migrations = false)]
async fn nc_4_every_unicode_space_of_the_adr_class_is_trimmed_before_counting(pool: PgPool) {
    migrate(&pool).await;
    let collation: (String, String) = sqlx::query_as(
        "SELECT datcollate, pg_encoding_to_char(encoding) FROM pg_database
         WHERE datname = current_database()",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(collation.1, "UTF8");

    let class = std::iter::once(0xa0)
        .chain(0x2000..=0x200a)
        .chain(std::iter::once(0x3000));
    for code in class {
        let pad = ch(code).to_string();
        let padded = format!("{pad}{pad}{pad}Nove car.{pad}{pad}");
        assert_eq!(
            refused(&pool, "creditor_forgave", &padded, Some(&padded)).await,
            "offsets_not_charged_reason_check",
            "U+{code:04X}"
        );
        let enough = format!("{pad}Dez caract{pad}");
        assert!(
            accepted(&pool, "creditor_forgave", &enough, Some(&enough)).await,
            "U+{code:04X}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_reason_rules_do_not_touch_barter_or_encontro(pool: PgPool) {
    migrate(&pool).await;

    assert!(accepted(&pool, "encontro", "curto", None).await);
    assert!(accepted(&pool, "encontro", "curto", Some("x")).await);
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_a_barter_that_carries_a_new_column_and_changes_nothing(pool: PgPool) {
    migrate_all(&pool).await;
    let kit = Kit::new();
    let contract_id = contract(&pool, &kit).await;
    revert_after(&pool, BEFORE_CARD_LABELS).await;
    for column in ["reason", "created_by", "reversed_by", "reversal_reason"] {
        let sale_id = sale(&pool, &kit).await;
        let id = barter(&pool, &kit, contract_id, sale_id, true).await;
        let value = if column.ends_with("reason") {
            "'x'"
        } else {
            "gen_random_uuid()"
        };
        let mut conn = pool.acquire().await.unwrap();
        run(
            &mut conn,
            &format!("UPDATE finance.offsets SET {column} = {value} WHERE id = '{id}'"),
        )
        .await
        .unwrap();
        run(&mut conn, REASON_DOWN).await.unwrap();
        run(&mut conn, VALIDATE_DOWN).await.unwrap();

        let error = run(&mut conn, GENERALIZE_DOWN).await.unwrap_err();

        assert!(error.contains("not plain barter"), "{column}: {error}");
        assert!(
            definition(&mut conn, "offsets_purpose_check")
                .await
                .is_some()
        );
        sqlx::query("DELETE FROM finance.offsets WHERE id = $1")
            .bind(id)
            .execute(&mut *conn)
            .await
            .unwrap();
        run(&mut conn, REASON_UP).await.unwrap();
    }
}

#[test]
fn every_offset_migration_calls_the_guard_before_and_after_its_change() {
    let call = "SELECT finance.assert_offsets_checks_known();";
    for (name, sql, calls) in [
        ("generalize up", GENERALIZE_UP, 2),
        ("generalize down", GENERALIZE_DOWN, 2),
        ("validate up", VALIDATE_UP, 2),
        ("validate down", VALIDATE_DOWN, 1),
        ("reason up", REASON_UP, 2),
        ("reason down", REASON_DOWN, 2),
    ] {
        assert_eq!(sql.matches(call).count(), calls, "{name}");
        assert!(sql.find(call).unwrap() < sql.find("ALTER TABLE").unwrap_or(usize::MAX));
    }
}

#[sqlx::test(migrations = false)]
async fn nc_4_the_rust_rules_and_the_check_agree_on_every_sample(pool: PgPool) {
    migrate(&pool).await;
    let reason = "Cliente quitou por fora";

    for (input, expected) in SAMPLES {
        assert_eq!(
            accepted(&pool, "not_charged", input, None).await,
            *expected,
            "reason {input:?}"
        );
        assert_eq!(
            accepted(&pool, "not_charged", reason, Some(input)).await,
            *expected,
            "reversal {input:?}"
        );
        assert_eq!(
            NOT_CHARGED_REASON.check(input).is_ok(),
            *expected,
            "{input:?}"
        );
        assert_eq!(REVERSAL_REASON.check(input).is_ok(), *expected, "{input:?}");
        if let Ok(trimmed) = NOT_CHARGED_REASON.check(input) {
            assert!(
                accepted(&pool, "creditor_forgave", &trimmed, Some(&trimmed)).await,
                "{trimmed:?}"
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_guard_refuses_a_missing_m1_check(pool: PgPool) {
    migrate(&pool).await;

    for name in [
        "offsets_purpose_check",
        "offsets_purpose_shape",
        "offsets_reversal_shape",
        "offsets_reason_check",
        "offsets_reversal_reason_check",
    ] {
        let mut tx = pool.begin().await.unwrap();
        run(
            &mut tx,
            &format!("ALTER TABLE finance.offsets DROP CONSTRAINT {name}"),
        )
        .await
        .unwrap();

        let error = run(&mut tx, GUARD).await.unwrap_err();

        assert!(error.contains("missing"), "{name}: {error}");
        assert!(error.contains(name), "{name}: {error}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_guard_refuses_a_check_with_an_unknown_name(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        "ALTER TABLE finance.offsets ADD CONSTRAINT offsets_purpose_check_old
           CHECK (purpose IN ('barter', 'encontro')) NOT VALID",
    )
    .await
    .unwrap();

    let error = run(&mut tx, GUARD).await.unwrap_err();

    assert!(error.contains("unknown checks"), "{error}");
    assert!(error.contains("offsets_purpose_check_old"), "{error}");
}

const ENCONTRO_REASON_CHECK: &str = r"CHECK (purpose <> 'encontro'
  OR (reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]'
      AND (reversal_reason IS NULL OR reversal_reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]')
      AND length(regexp_replace(reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$', '', 'g')) >= 1
      AND (reversal_reason IS NULL
           OR length(regexp_replace(reversal_reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$', '', 'g')) >= 10)))";

#[sqlx::test(migrations = false)]
async fn the_guard_knows_the_encontro_reason_check_of_adr_0048(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        &format!(
            "ALTER TABLE finance.offsets ADD CONSTRAINT offsets_encontro_reason_check
               {ENCONTRO_REASON_CHECK} NOT VALID"
        ),
    )
    .await
    .unwrap();

    run(&mut tx, GUARD).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_guard_refuses_another_text_under_the_encontro_reason_check_name(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        "ALTER TABLE finance.offsets ADD CONSTRAINT offsets_encontro_reason_check
           CHECK (purpose <> 'encontro' OR length(reason) >= 5) NOT VALID",
    )
    .await
    .unwrap();

    let error = run(&mut tx, GUARD).await.unwrap_err();

    assert!(error.contains("offsets_encontro_reason_check"), "{error}");
    assert!(error.contains("unknown text"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn the_guard_knows_the_ledger_purpose_of_adr_0047(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &rebuild_purposes("'ledger'", ""))
        .await
        .unwrap();

    run(&mut tx, GUARD).await.unwrap();

    assert!(purposes(&mut tx).await.contains(&"ledger".to_string()));
}

#[sqlx::test(migrations = false)]
async fn the_generalize_down_refuses_while_the_encontro_reason_check_exists(pool: PgPool) {
    migrate_all(&pool).await;
    revert_after(&pool, BEFORE_CARD_LABELS).await;
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, REASON_DOWN).await.unwrap();
    run(&mut tx, VALIDATE_DOWN).await.unwrap();
    run(
        &mut tx,
        &format!(
            "ALTER TABLE finance.offsets ADD CONSTRAINT offsets_encontro_reason_check
               {ENCONTRO_REASON_CHECK} NOT VALID"
        ),
    )
    .await
    .unwrap();

    let error = run(&mut tx, GENERALIZE_DOWN).await.unwrap_err();

    assert!(error.contains("later offset migrations"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn the_guard_runs_with_a_fixed_search_path_and_only_for_its_owner(pool: PgPool) {
    migrate(&pool).await;

    let (config, public): (Vec<String>, bool) = sqlx::query_as(
        "SELECT p.proconfig,
                has_function_privilege('public', p.oid, 'EXECUTE')
         FROM pg_proc p
         WHERE p.oid = 'finance.assert_offsets_checks_known()'::regprocedure",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(config, ["search_path=pg_catalog, pg_temp"]);
    assert!(!public);
}
