//! GD-16 (ADR 0046 R11.4, R12): what may still change on a grain-debt action, and nothing else.
use std::path::{Path, PathBuf};

use sqlx::Connection;
use sqlx::postgres::PgQueryResult;

use super::*;
use crate::infra::database::testing::outbox_types;

const SETTING: &str = concat!("inventory.anonymizing", "_partner");
const SETTER: &str = concat!("inventory.authorize", "_partner_anonymization");
const PURGED: &str = "inventory.PartnerPurged";

type Texts = (Option<String>, Option<String>);

async fn undo(
    pool: &PgPool,
    stock: &Stock,
    id: Uuid,
    reason: Option<&str>,
) -> Result<PgQueryResult, sqlx::Error> {
    let reversal = movement(pool, stock.company_id, "correction").await;
    sqlx::query(
        "UPDATE inventory.grain_debt_actions
         SET reversal_movement_id = $2, reversed_by = $3, reversed_at = now(), reversal_reason = $4
         WHERE id = $1",
    )
    .bind(id)
    .bind(reversal)
    .bind(Uuid::now_v7())
    .bind(reason)
    .execute(pool)
    .await
}

async fn set(
    conn: &mut PgConnection,
    id: Uuid,
    assignments: &str,
) -> Result<PgQueryResult, sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE inventory.grain_debt_actions SET {assignments} WHERE id = $1"
    )))
    .bind(id)
    .execute(conn)
    .await
}

fn assert_refused(result: Result<PgQueryResult, sqlx::Error>, what: &str) {
    let error = result.expect_err(what);
    assert_eq!(
        error.as_database_error().unwrap().constraint(),
        Some("grain_debt_actions_guard"),
        "{what}"
    );
}

async fn texts(pool: &PgPool, id: Uuid) -> Texts {
    sqlx::query_as("SELECT reason, reversal_reason FROM inventory.grain_debt_actions WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Every row without its two texts.
async fn figures(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT (to_jsonb(a) - ARRAY['reason', 'reversal_reason'])::text
         FROM inventory.grain_debt_actions a ORDER BY a.id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn forget(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
    entry: &InboxEntry,
) -> Option<u64> {
    PgGrainDebtRepository::with_open_months(pool.clone())
        .forget_waiver_reasons(company_id, partner_id, entry, &|_| action(partner_id))
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_purged_partner_keeps_his_waivers_without_the_typed_reasons(pool: PgPool) {
    let (here, elsewhere) = (stock(&pool).await, stock(&pool).await);
    let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
    let plain = insert(&pool, row(&here, "waive", ana)).await.unwrap();
    let undone = insert(&pool, row(&here, "waive", ana)).await.unwrap();
    undo(&pool, &here, undone, Some("Lançado na dívida errada"))
        .await
        .unwrap();
    let residue = Row {
        product_id: here.urea.id(),
        harvest_id: None,
        ..row(&here, "waive", ana)
    };
    let residue = insert(&pool, residue).await.unwrap();
    let mut untouched = Vec::new();
    for (stock, kind, owner) in [
        (&here, "charge", ana),
        (&here, "offset", ana),
        (&here, "waive", bruno),
        (&elsewhere, "waive", ana),
    ] {
        let id = insert(&pool, row(stock, kind, owner)).await.unwrap();
        untouched.push((id, texts(&pool, id).await));
    }
    let before = figures(&pool).await;
    let events = outbox_types(&pool).await.len();
    let entry = inbox(PURGED);

    assert_eq!(forget(&pool, here.company_id, ana, &entry).await, Some(3));
    assert_eq!(forget(&pool, here.company_id, ana, &entry).await, None);
    let later = inbox(PURGED);
    assert_eq!(forget(&pool, here.company_id, ana, &later).await, Some(0));

    let forgotten = || Some(FORGOTTEN_REASON.to_string());
    assert_eq!(texts(&pool, plain).await, (forgotten(), None));
    assert_eq!(texts(&pool, residue).await, (forgotten(), None));
    assert_eq!(texts(&pool, undone).await, (forgotten(), forgotten()));
    for (id, kept) in untouched {
        assert_eq!(texts(&pool, id).await, kept);
    }
    assert_eq!(figures(&pool).await, before);
    assert_eq!(outbox_types(&pool).await.len(), events + 1);
}

#[sqlx::test(migrations = false)]
async fn an_action_is_reversed_once_and_never_changed_otherwise(pool: PgPool) {
    let stock = stock(&pool).await;
    for (kind, reason) in [
        ("charge", None),
        ("offset", None),
        ("waive", Some("Lançado na dívida errada")),
    ] {
        let id = insert(&pool, row(&stock, kind, Uuid::now_v7()))
            .await
            .unwrap();
        let mut conn = pool.acquire().await.unwrap();
        for assignments in [
            "quantity = quantity + 1",
            "owner_id = gen_random_uuid()",
            "created_by = gen_random_uuid()",
            "reason = 'Outro motivo qualquer'",
            "reason = 'Removido a pedido do titular'",
            "reversed_at = now()",
            "reversal_movement_id = movement_id, reversed_by = created_by, reversed_at = now(), quantity = 1",
        ] {
            assert_refused(set(&mut conn, id, assignments).await, assignments);
        }
        drop(conn);

        undo(&pool, &stock, id, reason).await.unwrap();

        assert_refused(undo(&pool, &stock, id, reason).await, kind);
        assert_eq!(texts(&pool, id).await.1.as_deref(), reason);
    }
}

#[sqlx::test(migrations = false)]
async fn only_the_purge_of_that_partner_in_that_transaction_replaces_a_reason(pool: PgPool) {
    let stock = stock(&pool).await;
    let (company, ana) = (stock.company_id, Uuid::now_v7());
    let id = insert(&pool, row(&stock, "waive", ana)).await.unwrap();
    let forgotten = format!("reason = '{FORGOTTEN_REASON}'");
    let authorize = format!("SELECT {SETTER}($1, $2)");
    let mut conn = pool.acquire().await.unwrap();

    sqlx::query(
        "SELECT set_config($1, $2::text || ':' || $3::text || ':' || txid_current()::text, false)",
    )
    .bind(SETTING)
    .bind(company)
    .bind(ana)
    .execute(&mut *conn)
    .await
    .unwrap();
    assert_refused(set(&mut conn, id, &forgotten).await, "a session setting");

    let refused = [
        (
            company,
            Uuid::now_v7(),
            forgotten.clone(),
            "another partner",
        ),
        (Uuid::now_v7(), ana, forgotten.clone(), "another company"),
        (
            company,
            ana,
            "reason = 'Outro motivo qualquer'".to_string(),
            "another text",
        ),
        (
            company,
            ana,
            format!("{forgotten}, reversal_reason = '{FORGOTTEN_REASON}'"),
            "a reversal text out of nothing",
        ),
        (
            company,
            ana,
            format!("{forgotten}, quantity = quantity + 1"),
            "a figure along",
        ),
    ];
    for (company_id, partner_id, assignments, what) in refused {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(authorize.clone()))
            .bind(company_id)
            .bind(partner_id)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert_refused(set(&mut tx, id, &assignments).await, what);
    }

    let mut tx = conn.begin().await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(authorize))
        .bind(company)
        .bind(ana)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_refused(
        set(&mut conn, id, &forgotten).await,
        "another transaction of the same connection",
    );
    assert_eq!(
        texts(&pool, id).await.0.as_deref(),
        Some("Acordo com o produtor")
    );
}

fn mentioning(dir: &Path, text: &str, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_none_or(|name| name != "target") {
                mentioning(&path, text, found);
            }
        } else if path
            .extension()
            .is_some_and(|extension| extension == "rs" || extension == "sql")
            && std::fs::read_to_string(&path).unwrap().contains(text)
        {
            found.push(path.file_name().unwrap().into());
        }
    }
}

#[test]
fn only_the_repository_of_the_purge_opens_the_guard() {
    let backend = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let up = "20270228100000_add_grain_debt_actions_guard.up.sql";
    let down = "20270228100000_add_grain_debt_actions_guard.down.sql";

    for (text, expected) in [
        (SETTING, vec![up]),
        (SETTER, vec![down, up, "grain_debt_repository.rs"]),
    ] {
        let mut found = Vec::new();
        mentioning(&backend, text, &mut found);
        found.sort();
        assert_eq!(
            found,
            expected.iter().map(PathBuf::from).collect::<Vec<_>>()
        );
    }
}
