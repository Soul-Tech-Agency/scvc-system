use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

const FILL_VERSION: i64 = 20261215100000;
const VALIDATE_VERSION: i64 = 20261215100100;
const UP: &str = include_str!("../../../migrations/20261216100000_resync_partner_documents.up.sql");

async fn migrate_to(pool: &PgPool, version: i64) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
    sqlx::migrate!().run_to(version, pool).await.unwrap();
}

async fn run_sql(pool: &PgPool, sql: &str) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

fn at(value: &str) -> DateTime<Utc> {
    value.parse().unwrap()
}

async fn company(pool: &PgPool) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.companies (id, name, document, kind, version, created_at)
         VALUES ($1, 'Cerealista', '11222333000181', 'grain_merchant', 1, now())",
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn partner(
    pool: &PgPool,
    company_id: Uuid,
    document: Option<&str>,
    person_kind: Option<&str>,
    removed: bool,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.partners
           (id, company_id, name, normalized_name, phone, document, person_kind, types,
            created_at, deleted_at)
         VALUES ($1, $2, 'João', 'joao', '', $3, $4, ARRAY['producer'], $5, $6)",
    )
    .bind(id)
    .bind(company_id)
    .bind(document)
    .bind(person_kind)
    .bind(at("2026-03-02T12:00:00Z"))
    .bind(removed.then(|| at("2026-04-01T12:00:00Z")))
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn address(pool: &PgPool, partner_id: Uuid, city: &str) {
    sqlx::query(
        "INSERT INTO party.partner_addresses
           (partner_id, street, number, complement, district, city, city_code, state, zip)
         VALUES ($1, 'Rua A', '10', NULL, 'Centro', $2, '3506003', 'SP', '17010000')
         ON CONFLICT (partner_id) DO UPDATE SET city = EXCLUDED.city",
    )
    .bind(partner_id)
    .bind(city)
    .execute(pool)
    .await
    .unwrap();
}

async fn execute(pool: &PgPool, sql: &str, id: Uuid) {
    sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}

type Row = (Uuid, String, Option<String>, Option<DateTime<Utc>>, i64);

async fn documents_of(pool: &PgPool, partner_id: Uuid) -> Vec<Row> {
    sqlx::query_as(
        "SELECT id, document, state_registration, removed_at, version
         FROM party.partner_documents WHERE partner_id = $1 ORDER BY created_at, id",
    )
    .bind(partner_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn city_of_document(pool: &PgPool, partner_id: Uuid) -> Option<String> {
    sqlx::query_scalar(
        "SELECT x.city FROM party.partner_document_addresses x
         JOIN party.partner_documents d ON d.id = x.document_id
         WHERE d.partner_id = $1 AND d.removed_at IS NULL",
    )
    .bind(partner_id)
    .fetch_optional(pool)
    .await
    .unwrap()
}

async fn partner_state(pool: &PgPool, partner_id: Uuid) -> (Option<String>, Option<String>) {
    sqlx::query_as("SELECT person_kind, document_root FROM party.partners WHERE id = $1")
        .bind(partner_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

struct Drift {
    kept: Uuid,
    changed: Uuid,
    moved: Uuid,
    cleared: Uuid,
    removed: Uuid,
    fresh: Uuid,
    fresh_removed: Uuid,
    without: Uuid,
}

async fn drifted(pool: &PgPool) -> Drift {
    migrate_to(pool, FILL_VERSION - 1).await;
    let company_id = company(pool).await;
    let kept = partner(pool, company_id, Some("52998224725"), None, false).await;
    let changed = partner(pool, company_id, Some("11144477735"), None, false).await;
    let moved = partner(pool, company_id, Some("39053344705"), None, false).await;
    address(pool, moved, "Bauru").await;
    let cleared = partner(pool, company_id, Some("11444777000161"), None, false).await;
    let removed = partner(pool, company_id, Some("11444777000242"), None, false).await;
    migrate_to(pool, VALIDATE_VERSION).await;

    execute(
        pool,
        "UPDATE party.partners SET document = '12345678909', state_registration = '123' WHERE id = $1",
        changed,
    )
    .await;
    address(pool, moved, "Marília").await;
    execute(
        pool,
        "UPDATE party.partners SET document = NULL, person_kind = 'company' WHERE id = $1",
        cleared,
    )
    .await;
    execute(
        pool,
        "UPDATE party.partners SET deleted_at = '2026-05-01T12:00:00Z' WHERE id = $1",
        removed,
    )
    .await;
    let fresh = partner(pool, company_id, Some("11444777000323"), None, false).await;
    address(pool, fresh, "Garça").await;
    let fresh_removed = partner(
        pool,
        company_id,
        Some("11444777000404"),
        Some("company"),
        true,
    )
    .await;
    let without = partner(pool, company_id, None, Some("individual"), false).await;
    Drift {
        kept,
        changed,
        moved,
        cleared,
        removed,
        fresh,
        fresh_removed,
        without,
    }
}

#[sqlx::test(migrations = false)]
async fn an_unchanged_partner_keeps_its_document_untouched(pool: PgPool) {
    let drift = drifted(&pool).await;
    let before = documents_of(&pool, drift.kept).await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(documents_of(&pool, drift.kept).await, before);
}

#[sqlx::test(migrations = false)]
async fn a_changed_document_and_ie_are_copied_into_the_same_row(pool: PgPool) {
    let drift = drifted(&pool).await;
    let id = documents_of(&pool, drift.changed).await[0].0;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(
        documents_of(&pool, drift.changed).await,
        [(
            id,
            "12345678909".to_string(),
            Some("123".to_string()),
            None,
            1
        )]
    );
    assert_eq!(
        partner_state(&pool, drift.changed).await.1.as_deref(),
        Some("12345678909")
    );
}

#[sqlx::test(migrations = false)]
async fn a_changed_address_is_copied_into_the_document(pool: PgPool) {
    let drift = drifted(&pool).await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(
        city_of_document(&pool, drift.moved).await.as_deref(),
        Some("Marília")
    );
    assert_eq!(documents_of(&pool, drift.moved).await[0].4, 0);
}

#[sqlx::test(migrations = false)]
async fn a_cleared_document_is_removed_and_the_root_emptied(pool: PgPool) {
    let drift = drifted(&pool).await;

    sqlx::migrate!().run(&pool).await.unwrap();

    let rows = documents_of(&pool, drift.cleared).await;
    assert_eq!(rows.len(), 1);
    assert!(rows[0].3.is_some());
    assert_eq!(rows[0].4, 1);
    assert_eq!(
        partner_state(&pool, drift.cleared).await,
        (Some("company".to_string()), None)
    );
}

#[sqlx::test(migrations = false)]
async fn a_removed_partner_gets_its_document_removed_at_its_removal_time(pool: PgPool) {
    let drift = drifted(&pool).await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(
        documents_of(&pool, drift.removed).await[0].3,
        Some(at("2026-05-01T12:00:00Z"))
    );
}

#[sqlx::test(migrations = false)]
async fn a_partner_registered_after_the_fill_gets_its_document_kind_and_address(pool: PgPool) {
    let drift = drifted(&pool).await;

    sqlx::migrate!().run(&pool).await.unwrap();

    let rows = documents_of(&pool, drift.fresh).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, "11444777000323");
    assert_eq!(rows[0].3, None);
    assert_eq!(
        city_of_document(&pool, drift.fresh).await.as_deref(),
        Some("Garça")
    );
    assert_eq!(
        partner_state(&pool, drift.fresh).await,
        (Some("company".to_string()), Some("11444777".to_string()))
    );
    assert_eq!(
        documents_of(&pool, drift.fresh_removed).await[0].3,
        Some(at("2026-04-01T12:00:00Z"))
    );
    assert!(documents_of(&pool, drift.without).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn running_the_resync_again_changes_nothing(pool: PgPool) {
    let drift = drifted(&pool).await;
    sqlx::migrate!().run(&pool).await.unwrap();
    let snapshot = |pool: PgPool| async move {
        sqlx::query_scalar::<_, String>(
            "SELECT string_agg(concat_ws('|', id, document, state_registration, removed_at, version),
                               ',' ORDER BY id)
             FROM party.partner_documents",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = snapshot(pool.clone()).await;

    run_sql(&pool, UP).await.unwrap();

    assert_eq!(snapshot(pool.clone()).await, before);
    assert_eq!(documents_of(&pool, drift.kept).await[0].4, 0);
}

async fn own_fields(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', p.id, p.company_id, p.name, p.normalized_name, p.phone, p.document,
                          p.state_registration, p.types, p.created_at, p.deleted_at,
                          a.street, a.number, a.complement, a.district, a.city, a.city_code,
                          a.state, a.zip)
         FROM party.partners p LEFT JOIN party.partner_addresses a ON a.partner_id = p.id
         ORDER BY p.id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn kinds(pool: &PgPool) -> Vec<(Uuid, Option<String>)> {
    sqlx::query_as("SELECT id, person_kind FROM party.partners ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_resync_never_changes_a_partners_own_fields_or_address(pool: PgPool) {
    let drift = drifted(&pool).await;
    let before = own_fields(&pool).await;
    let kinds_before = kinds(&pool).await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(own_fields(&pool).await, before);
    let kinds_after = kinds(&pool).await;
    for ((id, before), (_, after)) in kinds_before.iter().zip(&kinds_after) {
        if before.is_some() {
            assert_eq!(before, after, "{id}");
        }
    }
    assert!(
        kinds_after
            .iter()
            .all(|(id, kind)| { *id == drift.without || *id == drift.cleared || kind.is_some() })
    );
}

#[sqlx::test(migrations = false)]
async fn a_cleared_address_is_removed_from_the_document(pool: PgPool) {
    let drift = drifted(&pool).await;
    execute(
        &pool,
        "DELETE FROM party.partner_addresses WHERE partner_id = $1",
        drift.moved,
    )
    .await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(city_of_document(&pool, drift.moved).await, None);
    assert_eq!(documents_of(&pool, drift.moved).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_document_cleared_by_one_partner_and_taken_by_another_moves_without_conflict(
    pool: PgPool,
) {
    migrate_to(&pool, FILL_VERSION - 1).await;
    let company_id = company(&pool).await;
    let first = partner(&pool, company_id, Some("11444777000161"), None, false).await;
    migrate_to(&pool, VALIDATE_VERSION).await;
    execute(
        &pool,
        "UPDATE party.partners SET document = NULL, person_kind = 'company' WHERE id = $1",
        first,
    )
    .await;
    let second = partner(&pool, company_id, Some("11444777000161"), None, false).await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert!(documents_of(&pool, first).await[0].3.is_some());
    let rows = documents_of(&pool, second).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, "11444777000161");
    assert_eq!(rows[0].3, None);
}

#[sqlx::test(migrations = false)]
async fn documents_passed_along_a_chain_of_partners_are_copied_without_conflict(pool: PgPool) {
    migrate_to(&pool, FILL_VERSION - 1).await;
    let company_id = company(&pool).await;
    let first = partner(&pool, company_id, Some("11444777000161"), None, false).await;
    let second = partner(&pool, company_id, Some("11444777000242"), None, false).await;
    migrate_to(&pool, VALIDATE_VERSION).await;
    execute(
        &pool,
        "UPDATE party.partners SET document = '11444777000323' WHERE id = $1",
        second,
    )
    .await;
    execute(
        &pool,
        "UPDATE party.partners SET document = '11444777000242' WHERE id = $1",
        first,
    )
    .await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(documents_of(&pool, first).await[0].1, "11444777000242");
    assert_eq!(documents_of(&pool, second).await[0].1, "11444777000323");
}

#[sqlx::test(migrations = false)]
async fn a_partner_removed_after_changing_its_document_keeps_the_old_row_removed_and_gets_the_new_one(
    pool: PgPool,
) {
    migrate_to(&pool, FILL_VERSION - 1).await;
    let company_id = company(&pool).await;
    let changed = partner(&pool, company_id, Some("11444777000161"), None, false).await;
    migrate_to(&pool, VALIDATE_VERSION).await;
    execute(
        &pool,
        "UPDATE party.partners SET document = '11444777000242',
           deleted_at = '2026-05-01T12:00:00Z' WHERE id = $1",
        changed,
    )
    .await;

    sqlx::migrate!().run(&pool).await.unwrap();

    let rows = documents_of(&pool, changed).await;
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| row.3 == Some(at("2026-05-01T12:00:00Z")))
    );
    assert!(rows.iter().any(|row| row.1 == "11444777000242"));
}

#[sqlx::test(migrations = false)]
async fn the_resync_down_file_runs_and_the_migration_applies_again(pool: PgPool) {
    drifted(&pool).await;
    sqlx::migrate!().run(&pool).await.unwrap();
    let down = include_str!("../../../migrations/20261216100000_resync_partner_documents.down.sql");

    run_sql(&pool, down).await.unwrap();
    run_sql(&pool, UP).await.unwrap();

    assert!(drifted_rows(&pool).await == 0);
}

async fn drifted_rows(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM party.partners p
         WHERE p.document IS NOT NULL AND p.deleted_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM party.partner_documents d
                           WHERE d.partner_id = p.id AND d.removed_at IS NULL
                             AND d.document = p.document)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn two_partners_that_swapped_documents_keep_their_rows_without_conflict(pool: PgPool) {
    migrate_to(&pool, FILL_VERSION - 1).await;
    let company_id = company(&pool).await;
    let first = partner(&pool, company_id, Some("11444777000161"), None, false).await;
    let second = partner(&pool, company_id, Some("11444777000242"), None, false).await;
    migrate_to(&pool, VALIDATE_VERSION).await;
    let first_id = documents_of(&pool, first).await[0].0;
    let second_id = documents_of(&pool, second).await[0].0;
    execute(
        &pool,
        "UPDATE party.partners SET document = NULL, person_kind = 'company' WHERE id = $1",
        first,
    )
    .await;
    execute(
        &pool,
        "UPDATE party.partners SET document = '11444777000161' WHERE id = $1",
        second,
    )
    .await;
    execute(
        &pool,
        "UPDATE party.partners SET document = '11444777000242' WHERE id = $1",
        first,
    )
    .await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(
        documents_of(&pool, first).await,
        [(first_id, "11444777000242".to_string(), None, None, 1)]
    );
    assert_eq!(
        documents_of(&pool, second).await,
        [(second_id, "11444777000161".to_string(), None, None, 1)]
    );
}

#[sqlx::test(migrations = false)]
async fn the_proof_raises_and_changes_nothing_when_a_row_it_cannot_repair_disagrees(pool: PgPool) {
    migrate_to(&pool, FILL_VERSION - 1).await;
    let company_id = company(&pool).await;
    let named = partner(&pool, company_id, Some("11444777000161"), None, false).await;
    migrate_to(&pool, VALIDATE_VERSION).await;
    execute(
        &pool,
        "UPDATE party.partner_documents SET unit_name = 'Matriz' WHERE partner_id = $1",
        named,
    )
    .await;
    execute(
        &pool,
        "UPDATE party.partners SET state_registration = '123' WHERE id = $1",
        named,
    )
    .await;
    let before = documents_of(&pool, named).await;

    let refused = sqlx::migrate!().run(&pool).await.unwrap_err().to_string();

    assert!(refused.contains("re-sync check failed"), "{refused}");
    assert_eq!(documents_of(&pool, named).await, before);
    let applied: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM party._sqlx_migrations
                        WHERE version = 20261216100000 AND success)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!applied);
}
