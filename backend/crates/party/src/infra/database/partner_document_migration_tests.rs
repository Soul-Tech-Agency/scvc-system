use sqlx::PgPool;
use uuid::Uuid;

const VERSION: i64 = 20261112100000;
const UP: &str =
    include_str!("../../../migrations/20261112100000_make_partner_document_optional.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20261112100000_make_partner_document_optional.down.sql");
const CONSTRAINTS: [&str; 3] = [
    "partners_person_kind_check",
    "partners_document_not_blank_check",
    "partners_document_or_person_kind_check",
];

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

async fn company(pool: &PgPool, document: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.companies (id, name, document, kind, version, created_at)
         VALUES ($1, 'Fazenda', $2, 'farm', 1, now())",
    )
    .bind(id)
    .bind(document)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn legacy(pool: &PgPool, company_id: Uuid, document: &str, removed: bool) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.partners
           (id, company_id, name, normalized_name, phone, document, types, created_at, deleted_at)
         VALUES ($1, $2, 'João', 'joao', '', $3, ARRAY['producer'], now(),
                 CASE WHEN $4 THEN now() END)",
    )
    .bind(id)
    .bind(company_id)
    .bind(document)
    .bind(removed)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn insert(
    pool: &PgPool,
    company_id: Uuid,
    document: Option<&str>,
    person_kind: Option<&str>,
    removed: bool,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.partners
           (id, company_id, name, normalized_name, phone, document, person_kind, types,
            created_at, deleted_at)
         VALUES ($1, $2, 'Maria', 'maria', '', $3, $4, ARRAY['producer'], now(),
                 CASE WHEN $5 THEN now() END)",
    )
    .bind(id)
    .bind(company_id)
    .bind(document)
    .bind(person_kind)
    .bind(removed)
    .execute(pool)
    .await
    .map(|_| id)
}

fn violation(error: sqlx::Error) -> (String, Option<String>) {
    let database = error.into_database_error().unwrap();
    (
        database.code().unwrap().to_string(),
        database.constraint().map(str::to_string),
    )
}

fn check(name: &str) -> (String, Option<String>) {
    ("23514".to_string(), Some(name.to_string()))
}

async fn unique_index(pool: &PgPool) -> String {
    sqlx::query_scalar("SELECT pg_get_indexdef('party.partners_company_document_key'::regclass)")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn constraints(pool: &PgPool) -> Vec<(String, bool)> {
    sqlx::query_as(
        "SELECT conname::text, convalidated FROM pg_constraint
         WHERE conrelid = 'party.partners'::regclass AND conname = ANY($1)
         ORDER BY conname",
    )
    .bind(CONSTRAINTS)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn column(pool: &PgPool, name: &str) -> Option<(String, String)> {
    sqlx::query_as(
        "SELECT data_type::text, is_nullable::text FROM information_schema.columns
         WHERE table_schema = 'party' AND table_name = 'partners' AND column_name = $1",
    )
    .bind(name)
    .fetch_optional(pool)
    .await
    .unwrap()
}

async fn migrated(pool: &PgPool) -> Uuid {
    migrate_to(pool, VERSION).await;
    company(pool, "11444777000161").await
}

#[sqlx::test(migrations = false)]
async fn up_makes_the_document_nullable_adds_the_kind_and_validates_three_named_checks(
    pool: PgPool,
) {
    migrate_to(&pool, VERSION - 1).await;
    let index = unique_index(&pool).await;

    run_sql(&pool, UP).await.unwrap();

    assert_eq!(
        column(&pool, "document").await,
        Some(("character varying".to_string(), "YES".to_string()))
    );
    assert_eq!(
        column(&pool, "person_kind").await,
        Some(("text".to_string(), "YES".to_string()))
    );
    let mut expected: Vec<(String, bool)> = CONSTRAINTS
        .iter()
        .map(|name| (name.to_string(), true))
        .collect();
    expected.sort();
    assert_eq!(constraints(&pool).await, expected);
    assert_eq!(unique_index(&pool).await, index);
}

#[sqlx::test(migrations = false)]
async fn up_validates_over_legacy_rows_active_and_removed(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let other = company(&pool, "11222333000181").await;
    legacy(&pool, farm, "52998224725", false).await;
    legacy(&pool, farm, "52998224725", true).await;
    legacy(&pool, farm, "11222333000181", false).await;
    legacy(&pool, other, "52998224725", false).await;

    sqlx::migrate!().run_to(VERSION, &pool).await.unwrap();

    assert!(constraints(&pool).await.iter().all(|(_, valid)| *valid));
    let kinds: Vec<Option<String>> = sqlx::query_scalar("SELECT person_kind FROM party.partners")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(kinds, vec![None; 4]);
}

#[sqlx::test(migrations = false)]
async fn the_kind_accepts_only_individual_company_or_null(pool: PgPool) {
    let farm = migrated(&pool).await;

    for (document, kind) in [
        ("52998224725", Some("individual")),
        ("11222333000181", Some("company")),
        ("11144477735", None),
    ] {
        insert(&pool, farm, Some(document), kind, false)
            .await
            .unwrap();
    }
    for kind in ["other", ""] {
        let refused = insert(&pool, farm, Some("12345678909"), Some(kind), false)
            .await
            .unwrap_err();
        assert_eq!(
            violation(refused),
            check("partners_person_kind_check"),
            "{kind}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_partner_needs_a_document_or_a_kind(pool: PgPool) {
    let farm = migrated(&pool).await;

    let refused = insert(&pool, farm, None, None, false).await.unwrap_err();
    assert_eq!(
        violation(refused),
        check("partners_document_or_person_kind_check")
    );
    insert(&pool, farm, None, Some("company"), false)
        .await
        .unwrap();
    let legacy_shape = insert(&pool, farm, Some("52998224725"), None, false)
        .await
        .unwrap();

    let refused = sqlx::query("UPDATE party.partners SET document = NULL WHERE id = $1")
        .bind(legacy_shape)
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        violation(refused),
        check("partners_document_or_person_kind_check")
    );
}

#[sqlx::test(migrations = false)]
async fn a_blank_document_is_refused_even_with_a_kind(pool: PgPool) {
    let farm = migrated(&pool).await;

    for blank in ["", "   "] {
        for kind in [None, Some("individual")] {
            let refused = insert(&pool, farm, Some(blank), kind, false)
                .await
                .unwrap_err();
            assert_eq!(
                violation(refused),
                check("partners_document_not_blank_check"),
                "{blank:?} {kind:?}"
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn null_documents_never_collide_and_a_present_one_stays_unique_per_company(pool: PgPool) {
    let farm = migrated(&pool).await;
    let other = company(&pool, "11222333000181").await;

    insert(&pool, farm, None, Some("individual"), false)
        .await
        .unwrap();
    insert(&pool, farm, None, Some("individual"), false)
        .await
        .unwrap();
    insert(&pool, farm, Some("52998224725"), None, false)
        .await
        .unwrap();
    let refused = insert(&pool, farm, Some("52998224725"), Some("individual"), false)
        .await
        .unwrap_err();
    assert_eq!(
        violation(refused),
        (
            "23505".to_string(),
            Some("partners_company_document_key".to_string())
        )
    );
    insert(&pool, other, Some("52998224725"), None, false)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn down_refuses_while_an_active_or_a_removed_partner_has_no_document(pool: PgPool) {
    let farm = migrated(&pool).await;

    for removed in [false, true] {
        let id = insert(&pool, farm, None, Some("company"), removed)
            .await
            .unwrap();

        let refused = run_sql(&pool, DOWN).await.unwrap_err().to_string();

        assert!(
            refused.contains(
                "party.partners has partners without a document: the optional document migration cannot be reverted"
            ),
            "{refused}"
        );
        assert!(column(&pool, "person_kind").await.is_some());
        sqlx::query("DELETE FROM party.partners WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn down_restores_not_null_and_drops_the_kind_and_the_checks_keeping_the_rows(pool: PgPool) {
    let farm = migrated(&pool).await;
    let kept = insert(&pool, farm, Some("52998224725"), Some("individual"), false)
        .await
        .unwrap();

    run_sql(&pool, DOWN).await.unwrap();

    assert_eq!(
        column(&pool, "document").await,
        Some(("character varying".to_string(), "NO".to_string()))
    );
    assert_eq!(column(&pool, "person_kind").await, None);
    assert!(constraints(&pool).await.is_empty());
    let document: String = sqlx::query_scalar("SELECT document FROM party.partners WHERE id = $1")
        .bind(kept)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(document, "52998224725");
    let refused = sqlx::query(
        "INSERT INTO party.partners
           (id, company_id, name, normalized_name, phone, document, types, created_at)
         VALUES ($1, $2, 'Maria', 'maria', '', NULL, ARRAY['producer'], now())",
    )
    .bind(Uuid::now_v7())
    .bind(farm)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(violation(refused).0, "23502");
}
