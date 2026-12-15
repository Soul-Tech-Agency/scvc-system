//! QA [Backend] #79 B1: migration `20261112100000` on real-shaped data, through
//! sqlx's own up and down paths, and its order against the #71 S5 party
//! migrations (`20261110180000`, `20261110185000`, branch
//! `build/be-71-s5-party`), copied as fixtures into
//! `tests/fixtures/qa_s5_party_migrations`.

use std::borrow::Cow;

use sqlx::PgPool;
use sqlx::migrate::{MigrateError, Migration, Migrator};
use uuid::Uuid;

const B1: i64 = 20261112100000;
const S5: [i64; 2] = [20261110180000, 20261110185000];

async fn outbox(pool: &PgPool) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
}

fn s5_migrations() -> Vec<Migration> {
    sqlx::migrate!("tests/fixtures/qa_s5_party_migrations")
        .migrations
        .into_owned()
}

/// The party migrator of this branch with its migrations replaced, keeping its
/// table name and schema (`sqlx.toml`).
fn party_with(mut migrations: Vec<Migration>) -> Migrator {
    migrations.sort();
    Migrator {
        migrations: Cow::Owned(migrations),
        ..sqlx::migrate!()
    }
}

fn up_to_b1() -> Vec<Migration> {
    sqlx::migrate!()
        .migrations
        .iter()
        .filter(|migration| migration.version <= B1)
        .cloned()
        .collect()
}

/// What this branch ships (base + B1).
fn b1_binary() -> Migrator {
    party_with(up_to_b1())
}

/// What the S5 branch ships (base + S5, no B1).
fn s5_binary() -> Migrator {
    let mut migrations: Vec<Migration> = up_to_b1()
        .into_iter()
        .filter(|migration| migration.version != B1)
        .collect();
    migrations.extend(s5_migrations());
    party_with(migrations)
}

/// The merged release (base + S5 + B1).
fn merged_binary() -> Migrator {
    let mut migrations = up_to_b1();
    migrations.extend(s5_migrations());
    party_with(migrations)
}

async fn applied(pool: &PgPool) -> Vec<(i64, bool)> {
    sqlx::query_as(
        "SELECT version, success FROM party._sqlx_migrations
         WHERE version >= 20261110000000 ORDER BY installed_on, version",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn has_column(pool: &PgPool, name: &str) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.columns
         WHERE table_schema = 'party' AND table_name = 'partners' AND column_name = $1)",
    )
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn validated(pool: &PgPool) -> Vec<(String, bool)> {
    sqlx::query_as(
        "SELECT conname::text, convalidated FROM pg_constraint
         WHERE conrelid = 'party.partners'::regclass
           AND conname IN ('partners_person_kind_check', 'partners_document_not_blank_check',
                           'partners_document_or_person_kind_check', 'partners_group_company_fkey')
         ORDER BY conname",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn assert_both_schemas(pool: &PgPool) {
    assert!(has_column(pool, "person_kind").await);
    assert!(has_column(pool, "group_id").await);
    assert_eq!(
        validated(pool).await,
        [
            ("partners_document_not_blank_check".to_string(), true),
            ("partners_document_or_person_kind_check".to_string(), true),
            ("partners_group_company_fkey".to_string(), true),
            ("partners_person_kind_check".to_string(), true),
        ]
    );
}

// B1 deployed first, then the merged release: sqlx 0.9 applies the two lower
// S5 versions after the higher B1 one (out of order), all successful.
#[sqlx::test(migrations = false)]
async fn the_merged_release_applies_the_lower_s5_versions_after_b1(pool: PgPool) {
    outbox(&pool).await;
    b1_binary().run(&pool).await.unwrap();
    company_with_partners(&pool).await;

    merged_binary().run(&pool).await.unwrap();

    let order = applied(&pool).await;
    assert_eq!(order, [(B1, true), (S5[0], true), (S5[1], true)]);
    assert_both_schemas(&pool).await;
    // Idempotent: a restart applies nothing more and refuses nothing.
    merged_binary().run(&pool).await.unwrap();
    assert_eq!(applied(&pool).await, order);
}

// S5 deployed first, then the merged release: B1 applies normally.
#[sqlx::test(migrations = false)]
async fn the_merged_release_applies_b1_after_s5(pool: PgPool) {
    outbox(&pool).await;
    s5_binary().run(&pool).await.unwrap();
    company_with_partners(&pool).await;

    merged_binary().run(&pool).await.unwrap();

    assert_eq!(
        applied(&pool).await,
        [(S5[0], true), (S5[1], true), (B1, true)]
    );
    assert_both_schemas(&pool).await;
}

// A binary that lacks an applied version refuses to start (both directions):
// B1 applied, then an S5-only binary; S5 applied, then a B1-only binary.
#[sqlx::test(migrations = false)]
async fn a_binary_missing_an_applied_version_refuses_to_migrate(pool: PgPool) {
    outbox(&pool).await;
    b1_binary().run(&pool).await.unwrap();

    let refused = s5_binary().run(&pool).await.unwrap_err();

    assert!(
        matches!(refused, MigrateError::VersionMissing(version) if version == B1),
        "{refused:?}"
    );
    assert!(!has_column(&pool, "group_id").await);
}

#[sqlx::test(migrations = false)]
async fn a_b1_only_binary_refuses_a_database_with_s5_applied(pool: PgPool) {
    outbox(&pool).await;
    s5_binary().run(&pool).await.unwrap();

    let refused = b1_binary().run(&pool).await.unwrap_err();

    assert!(
        matches!(refused, MigrateError::VersionMissing(version) if S5.contains(&version)),
        "{refused:?}"
    );
    assert!(!has_column(&pool, "person_kind").await);
}

/// Real-shaped rows before B1: two companies, active and removed partners,
/// the same document in two companies and once removed, partners with
/// several phones, a payment account and a tax-free legacy row (no phone).
async fn company_with_partners(pool: &PgPool) -> (Uuid, Uuid) {
    let mut companies = Vec::new();
    for document in ["11444777000161", "11222333000181"] {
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
        companies.push(id);
    }
    let rows = [
        (companies[0], "52998224725", "+5514999990001", false),
        (companies[0], "52998224725", "+5514999990002", true),
        (companies[0], "11222333000181", "", false),
        (companies[0], "11144477735", "+5514999990003", false),
        (companies[1], "52998224725", "+5514999990004", false),
        (companies[1], "39053344705", "", true),
    ];
    for (company_id, document, phone, removed) in rows {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.partners
               (id, company_id, name, normalized_name, phone, document, types, created_at,
                deleted_at)
             VALUES ($1, $2, 'João', 'joao', $3, $4, ARRAY['producer'], now(),
                     CASE WHEN $5 THEN now() END)",
        )
        .bind(id)
        .bind(company_id)
        .bind(phone)
        .bind(document)
        .bind(removed)
        .execute(pool)
        .await
        .unwrap();
        if !phone.is_empty() {
            for (position, number, main) in [(1, phone, true), (2, "+5514988887777", false)] {
                sqlx::query(
                    "INSERT INTO party.partner_phones
                       (id, company_id, partner_id, position, phone, is_main, created_at)
                     VALUES ($1, $2, $3, $4, $5, $6, now())",
                )
                .bind(Uuid::now_v7())
                .bind(company_id)
                .bind(id)
                .bind(position as i16)
                .bind(number)
                .bind(main)
                .execute(pool)
                .await
                .unwrap();
            }
        }
    }
    (companies[0], companies[1])
}

/// Every partner and phone row, in a stable text form.
async fn fingerprint(pool: &PgPool) -> (i64, i64, String) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM party.partners),
                (SELECT count(*) FROM party.partner_phones),
                md5(coalesce((SELECT string_agg(concat_ws('|', id, company_id, name, phone,
                     document, types::text, created_at, deleted_at), ',' ORDER BY id)
                   FROM party.partners), '')
                    || coalesce((SELECT string_agg(concat_ws('|', id, partner_id, position, phone,
                     is_main), ',' ORDER BY id) FROM party.partner_phones), ''))",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn document_nullable(pool: &PgPool) -> String {
    sqlx::query_scalar(
        "SELECT is_nullable::text FROM information_schema.columns
         WHERE table_schema = 'party' AND table_name = 'partners' AND column_name = 'document'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

// Up, down and up again through sqlx's own migrator (transactional apply and
// undo), on real-shaped rows: nothing is lost or changed.
#[sqlx::test(migrations = false)]
async fn up_down_up_through_sqlx_keeps_every_partner_and_phone(pool: PgPool) {
    outbox(&pool).await;
    b1_binary().run_to(B1 - 1, &pool).await.unwrap();
    company_with_partners(&pool).await;
    let before = fingerprint(&pool).await;
    assert_eq!((before.0, before.1), (6, 8));

    b1_binary().run(&pool).await.unwrap();
    assert_eq!(fingerprint(&pool).await, before);
    assert_eq!(document_nullable(&pool).await, "YES");
    let kinds: i64 =
        sqlx::query_scalar("SELECT count(*) FROM party.partners WHERE person_kind IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kinds, 0);

    b1_binary().undo(&pool, B1 - 1).await.unwrap();
    assert_eq!(fingerprint(&pool).await, before);
    assert_eq!(document_nullable(&pool).await, "NO");
    assert!(!has_column(&pool, "person_kind").await);

    b1_binary().run(&pool).await.unwrap();
    assert_eq!(fingerprint(&pool).await, before);
    assert_eq!(document_nullable(&pool).await, "YES");
}

// Down through sqlx while a removed partner has no document: refused, the
// whole undo is rolled back, the version stays applied and no row changes.
#[sqlx::test(migrations = false)]
async fn sqlx_undo_is_refused_and_rolled_back_with_a_removed_partner_without_document(
    pool: PgPool,
) {
    outbox(&pool).await;
    b1_binary().run(&pool).await.unwrap();
    let (farm, _) = company_with_partners(&pool).await;
    sqlx::query(
        "INSERT INTO party.partners
           (id, company_id, name, normalized_name, phone, document, person_kind, types,
            created_at, deleted_at)
         VALUES ($1, $2, 'Maria', 'maria', '', NULL, 'individual', ARRAY['producer'], now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(farm)
    .execute(&pool)
    .await
    .unwrap();
    let before = fingerprint(&pool).await;

    let refused = b1_binary().undo(&pool, B1 - 1).await.unwrap_err();

    assert!(
        refused.to_string().contains(
            "partners without a document: the optional document migration cannot be reverted"
        ),
        "{refused}"
    );
    assert_eq!(fingerprint(&pool).await, before);
    assert!(has_column(&pool, "person_kind").await);
    assert_eq!(document_nullable(&pool).await, "YES");
    let still: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM party._sqlx_migrations WHERE version = $1 AND success)",
    )
    .bind(B1)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(still);
}

// A corrupt legacy row (blank document) fails the VALIDATE: the up is rolled
// back entirely and the version is not recorded, so the next start retries.
#[sqlx::test(migrations = false)]
async fn a_blank_legacy_document_rolls_the_whole_up_back(pool: PgPool) {
    outbox(&pool).await;
    b1_binary().run_to(B1 - 1, &pool).await.unwrap();
    let (farm, _) = company_with_partners(&pool).await;
    sqlx::query(
        "INSERT INTO party.partners
           (id, company_id, name, normalized_name, phone, document, types, created_at)
         VALUES ($1, $2, 'Vazio', 'vazio', '', '  ', ARRAY['producer'], now())",
    )
    .bind(Uuid::now_v7())
    .bind(farm)
    .execute(&pool)
    .await
    .unwrap();
    let before = fingerprint(&pool).await;

    assert!(b1_binary().run(&pool).await.is_err());

    assert_eq!(fingerprint(&pool).await, before);
    assert_eq!(document_nullable(&pool).await, "NO");
    assert!(!has_column(&pool, "person_kind").await);
    let recorded: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM party._sqlx_migrations WHERE version = $1)",
    )
    .bind(B1)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!recorded);
}
