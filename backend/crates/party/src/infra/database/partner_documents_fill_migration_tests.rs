use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

const VERSION: i64 = 20261215100000;
const VALIDATE_VERSION: i64 = 20261215100100;
const UP: &str = include_str!("../../../migrations/20261215100000_add_partner_documents.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20261215100000_add_partner_documents.down.sql");
const VALIDATE_DOWN: &str =
    include_str!("../../../migrations/20261215100100_validate_partner_merged_into.down.sql");

async fn migrate_to(pool: &PgPool, version: i64) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
    sqlx::migrate!().run_to(version, pool).await.unwrap();
}

async fn migrate_all(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!().run(pool).await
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

struct Seed<'a> {
    document: Option<&'a str>,
    state_registration: Option<&'a str>,
    person_kind: Option<&'a str>,
    removed: bool,
}

impl<'a> Seed<'a> {
    fn of(document: &'a str) -> Self {
        Self {
            document: Some(document),
            state_registration: None,
            person_kind: None,
            removed: false,
        }
    }

    fn without_document(person_kind: &'a str) -> Self {
        Self {
            document: None,
            state_registration: None,
            person_kind: Some(person_kind),
            removed: false,
        }
    }

    fn ie(mut self, value: &'a str) -> Self {
        self.state_registration = Some(value);
        self
    }

    fn kind(mut self, value: &'a str) -> Self {
        self.person_kind = Some(value);
        self
    }

    fn removed(mut self) -> Self {
        self.removed = true;
        self
    }
}

async fn partner(pool: &PgPool, company_id: Uuid, seed: Seed<'_>) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.partners
           (id, company_id, name, normalized_name, phone, document, state_registration,
            person_kind, types, created_at, deleted_at)
         VALUES ($1, $2, 'João', 'joao', '', $3, $4, $5, ARRAY['producer'], $6, $7)",
    )
    .bind(id)
    .bind(company_id)
    .bind(seed.document)
    .bind(seed.state_registration)
    .bind(seed.person_kind)
    .bind(at("2026-03-02T12:00:00Z"))
    .bind(seed.removed.then(|| at("2026-04-01T12:00:00Z")))
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn address(pool: &PgPool, partner_id: Uuid, complement: Option<&str>) {
    sqlx::query(
        "INSERT INTO party.partner_addresses
           (partner_id, street, number, complement, district, city, city_code, state, zip)
         VALUES ($1, 'Rua A', '10', $2, 'Centro', 'Bauru', '3506003', 'SP', '17010000')",
    )
    .bind(partner_id)
    .bind(complement)
    .execute(pool)
    .await
    .unwrap();
}

type DocumentRow = (
    Uuid,
    Option<String>,
    String,
    Option<String>,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    i64,
);

async fn documents_of(pool: &PgPool, partner_id: Uuid) -> Vec<DocumentRow> {
    sqlx::query_as(
        "SELECT company_id, unit_name, document, state_registration, created_at, removed_at, version
         FROM party.partner_documents WHERE partner_id = $1",
    )
    .bind(partner_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn document_address_of(
    pool: &PgPool,
    partner_id: Uuid,
) -> Vec<(Uuid, String, Option<String>)> {
    sqlx::query_as(
        "SELECT x.company_id, x.street, x.complement
         FROM party.partner_document_addresses x
         JOIN party.partner_documents d ON d.id = x.document_id
         WHERE d.partner_id = $1",
    )
    .bind(partner_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn identity(pool: &PgPool, partner_id: Uuid) -> (Option<String>, Option<String>) {
    sqlx::query_as("SELECT person_kind, document_root FROM party.partners WHERE id = $1")
        .bind(partner_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn exists(pool: &PgPool, name: &str) -> bool {
    sqlx::query_scalar::<_, Option<String>>("SELECT to_regclass($1)::text")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
        .is_some()
}

async fn partners_snapshot(pool: &PgPool) -> Vec<serde_json::Value> {
    sqlx::query_scalar(
        "SELECT to_jsonb(p) - 'document_root' - 'merged_into_partner_id' - 'person_kind'
         FROM party.partners p ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn addresses_snapshot(pool: &PgPool) -> Vec<serde_json::Value> {
    sqlx::query_scalar("SELECT to_jsonb(a) FROM party.partner_addresses a ORDER BY partner_id")
        .fetch_all(pool)
        .await
        .unwrap()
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

fn unique(name: &str) -> (String, Option<String>) {
    ("23505".to_string(), Some(name.to_string()))
}

async fn insert_document(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
    document: &str,
    state_registration: Option<&str>,
    unit_name: Option<&str>,
    removed: bool,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.partner_documents
           (id, company_id, partner_id, unit_name, document, state_registration, created_at, removed_at)
         VALUES ($1, $2, $3, $4, $5, $6, now(), CASE WHEN $7 THEN now() END)",
    )
    .bind(id)
    .bind(company_id)
    .bind(partner_id)
    .bind(unit_name)
    .bind(document)
    .bind(state_registration)
    .bind(removed)
    .execute(pool)
    .await
    .map(|_| id)
}

#[sqlx::test(migrations = false)]
async fn the_fill_gives_a_cpf_partner_one_document_with_its_ie_and_address(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, Seed::of("52998224725").ie("110042490114")).await;
    address(&pool, joao, None).await;

    migrate_all(&pool).await.unwrap();

    assert_eq!(
        documents_of(&pool, joao).await,
        [(
            farm,
            None,
            "52998224725".to_string(),
            Some("110042490114".to_string()),
            at("2026-03-02T12:00:00Z"),
            None,
            0
        )]
    );
    assert_eq!(
        document_address_of(&pool, joao).await,
        [(farm, "Rua A".to_string(), None)]
    );
}

#[sqlx::test(migrations = false)]
async fn the_fill_gives_a_cnpj_partner_one_document_with_its_exempt_ie_and_address(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let frigo = partner(&pool, farm, Seed::of("11222333000181").ie("ISENTO")).await;
    address(&pool, frigo, Some("Galpão 2")).await;

    migrate_all(&pool).await.unwrap();

    let documents = documents_of(&pool, frigo).await;
    assert_eq!(documents.len(), 1);
    assert_eq!(documents[0].2, "11222333000181");
    assert_eq!(documents[0].3.as_deref(), Some("ISENTO"));
    assert_eq!(
        document_address_of(&pool, frigo).await,
        [(farm, "Rua A".to_string(), Some("Galpão 2".to_string()))]
    );
}

#[sqlx::test(migrations = false)]
async fn a_partner_without_an_address_gets_a_document_without_address(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, Seed::of("52998224725")).await;

    migrate_all(&pool).await.unwrap();

    assert_eq!(documents_of(&pool, joao).await[0].3, None);
    assert!(document_address_of(&pool, joao).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_removed_partner_gets_its_document_removed_at_its_removal_time(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let gone = partner(&pool, farm, Seed::of("11222333000181").removed()).await;
    let active = partner(&pool, farm, Seed::of("11222333000181")).await;

    migrate_all(&pool).await.unwrap();

    assert_eq!(
        documents_of(&pool, gone).await[0].5,
        Some(at("2026-04-01T12:00:00Z"))
    );
    assert_eq!(documents_of(&pool, active).await[0].5, None);
}

#[sqlx::test(migrations = false)]
async fn a_partner_without_a_document_gets_no_document_and_no_root(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let maria = partner(&pool, farm, Seed::without_document("individual")).await;
    address(&pool, maria, None).await;

    migrate_all(&pool).await.unwrap();

    assert!(documents_of(&pool, maria).await.is_empty());
    assert_eq!(count(&pool, "party.partner_document_addresses").await, 0);
    assert_eq!(
        identity(&pool, maria).await,
        (Some("individual".to_string()), None)
    );
}

#[sqlx::test(migrations = false)]
async fn fills_a_missing_person_kind_from_the_document_length(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let cpf = partner(&pool, farm, Seed::of("52998224725")).await;
    let cnpj = partner(&pool, farm, Seed::of("11222333000181")).await;
    let removed = partner(&pool, farm, Seed::of("11144477735").removed()).await;

    migrate_all(&pool).await.unwrap();

    assert_eq!(identity(&pool, cpf).await.0.as_deref(), Some("individual"));
    assert_eq!(identity(&pool, cnpj).await.0.as_deref(), Some("company"));
    assert_eq!(
        identity(&pool, removed).await.0.as_deref(),
        Some("individual")
    );
}

#[sqlx::test(migrations = false)]
async fn keeps_a_person_kind_already_set(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let set = partner(&pool, farm, Seed::of("52998224725").kind("individual")).await;

    migrate_all(&pool).await.unwrap();

    assert_eq!(identity(&pool, set).await.0.as_deref(), Some("individual"));
}

#[sqlx::test(migrations = false)]
async fn fills_the_root_with_the_cnpj_first_eight_characters_or_the_whole_cpf(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let cpf = partner(&pool, farm, Seed::of("52998224725")).await;
    let cnpj = partner(&pool, farm, Seed::of("11222333000181")).await;

    migrate_all(&pool).await.unwrap();

    assert_eq!(identity(&pool, cpf).await.1.as_deref(), Some("52998224725"));
    assert_eq!(identity(&pool, cnpj).await.1.as_deref(), Some("11222333"));
}

#[sqlx::test(migrations = false)]
async fn the_fill_changes_no_existing_value(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let other = company(&pool, "11222333000181").await;
    let kept = partner(
        &pool,
        farm,
        Seed::of("52998224725").kind("individual").ie("123"),
    )
    .await;
    address(&pool, kept, Some("Casa")).await;
    partner(&pool, farm, Seed::of("11222333000181").removed()).await;
    partner(&pool, farm, Seed::without_document("company")).await;
    partner(&pool, other, Seed::of("52998224725").ie("ISENTO")).await;
    let partners_before = partners_snapshot(&pool).await;
    let addresses_before = addresses_snapshot(&pool).await;

    migrate_all(&pool).await.unwrap();

    assert_eq!(partners_snapshot(&pool).await, partners_before);
    assert_eq!(addresses_snapshot(&pool).await, addresses_before);
    assert_eq!(identity(&pool, kept).await.0.as_deref(), Some("individual"));
}

#[sqlx::test(migrations = false)]
async fn the_counts_match_per_company(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let other = company(&pool, "11222333000181").await;
    for (company_id, seed) in [
        (farm, Seed::of("52998224725")),
        (farm, Seed::of("11222333000181").removed()),
        (farm, Seed::without_document("company")),
        (other, Seed::of("52998224725")),
        (other, Seed::of("11144477735")),
    ] {
        let id = partner(&pool, company_id, seed).await;
        address(&pool, id, None).await;
    }

    migrate_all(&pool).await.unwrap();

    let per_company: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT company_id, count(*) FROM party.partner_documents GROUP BY company_id ORDER BY company_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut expected = vec![(farm, 2), (other, 2)];
    expected.sort();
    assert_eq!(per_company, expected);
    assert_eq!(count(&pool, "party.partner_document_addresses").await, 4);
}

#[sqlx::test(migrations = false)]
async fn copies_a_one_digit_state_registration(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, Seed::of("52998224725").ie("7")).await;

    migrate_all(&pool).await.unwrap();

    assert_eq!(documents_of(&pool, joao).await[0].3.as_deref(), Some("7"));
}

#[sqlx::test(migrations = false)]
async fn refuses_a_state_registration_the_new_check_would_refuse_and_changes_nothing(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, Seed::of("52998224725").ie("12A")).await;

    let refused = migrate_all(&pool).await.unwrap_err().to_string();

    assert!(refused.contains("state registrations"), "{refused}");
    assert!(!exists(&pool, "party.partner_documents").await);
    assert_eq!(identity_before_fill(&pool, joao).await, None);
}

async fn identity_before_fill(pool: &PgPool, partner_id: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT person_kind FROM party.partners WHERE id = $1")
        .bind(partner_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_full_cnpj_is_active_on_one_document_per_company(pool: PgPool) {
    migrate_to(&pool, VALIDATE_VERSION).await;
    let farm = company(&pool, "11444777000161").await;
    let other = company(&pool, "11222333000181").await;
    let a = partner(&pool, farm, Seed::without_document("company")).await;
    let b = partner(&pool, farm, Seed::without_document("company")).await;
    let c = partner(&pool, other, Seed::without_document("company")).await;
    insert_document(&pool, farm, a, "11444777000242", Some("123"), None, false)
        .await
        .unwrap();

    let refused = insert_document(&pool, farm, b, "11444777000242", Some("456"), None, false)
        .await
        .unwrap_err();

    assert_eq!(violation(refused), unique("partner_documents_cnpj_key"));
    insert_document(&pool, farm, b, "11444777000242", None, None, true)
        .await
        .unwrap();
    insert_document(&pool, other, c, "11444777000242", None, None, false)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_cpf_is_active_once_per_numeric_ie_and_once_without_one(pool: PgPool) {
    migrate_to(&pool, VALIDATE_VERSION).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, Seed::without_document("individual")).await;
    let cpf = "52998224725";
    insert_document(&pool, farm, joao, cpf, Some("123"), None, false)
        .await
        .unwrap();
    insert_document(&pool, farm, joao, cpf, Some("456"), None, false)
        .await
        .unwrap();
    insert_document(&pool, farm, joao, cpf, None, None, false)
        .await
        .unwrap();

    let same_ie = insert_document(&pool, farm, joao, cpf, Some("123"), None, false)
        .await
        .unwrap_err();
    let exempt = insert_document(&pool, farm, joao, cpf, Some("ISENTO"), None, false)
        .await
        .unwrap_err();

    assert_eq!(violation(same_ie), unique("partner_documents_cpf_ie_key"));
    assert_eq!(violation(exempt), unique("partner_documents_cpf_ie_key"));
    insert_document(&pool, farm, joao, cpf, Some("123"), None, true)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_plain_cpf_index_covers_active_cpfs_only(pool: PgPool) {
    migrate_to(&pool, VALIDATE_VERSION).await;

    let definition: String =
        sqlx::query_scalar("SELECT pg_get_indexdef('party.partner_documents_cpf_idx'::regclass)")
            .fetch_one(&pool)
            .await
            .unwrap();

    assert!(!definition.contains("UNIQUE"), "{definition}");
    assert!(definition.contains("removed_at IS NULL"), "{definition}");
    assert!(definition.contains("= 11"), "{definition}");
}

#[sqlx::test(migrations = false)]
async fn refuses_a_masked_ie_a_blank_document_and_a_unit_name_out_of_bounds(pool: PgPool) {
    migrate_to(&pool, VALIDATE_VERSION).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, Seed::without_document("individual")).await;
    let long = "a".repeat(201);

    let masked = insert_document(
        &pool,
        farm,
        joao,
        "52998224725",
        Some("110.042"),
        None,
        false,
    )
    .await
    .unwrap_err();
    let blank = insert_document(&pool, farm, joao, "", None, None, false)
        .await
        .unwrap_err();
    let empty_name = insert_document(&pool, farm, joao, "52998224725", None, Some(""), false)
        .await
        .unwrap_err();
    let long_name = insert_document(&pool, farm, joao, "52998224725", None, Some(&long), false)
        .await
        .unwrap_err();

    assert_eq!(violation(masked), check("partner_documents_ie_check"));
    assert_eq!(violation(blank), check("partner_documents_document_check"));
    assert_eq!(
        violation(empty_name),
        check("partner_documents_unit_name_check")
    );
    assert_eq!(
        violation(long_name),
        check("partner_documents_unit_name_check")
    );
}

#[sqlx::test(migrations = false)]
async fn a_document_belongs_to_a_partner_of_its_own_company(pool: PgPool) {
    migrate_to(&pool, VALIDATE_VERSION).await;
    let farm = company(&pool, "11444777000161").await;
    let other = company(&pool, "11222333000181").await;
    let joao = partner(&pool, farm, Seed::without_document("individual")).await;

    let refused = insert_document(&pool, other, joao, "52998224725", None, None, false)
        .await
        .unwrap_err();

    assert_eq!(
        violation(refused),
        (
            "23503".to_string(),
            Some("partner_documents_partner_fk".to_string())
        )
    );
}

async fn merge_into(pool: &PgPool, source: Uuid, target: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE party.partners SET merged_into_partner_id = $2 WHERE id = $1")
        .bind(source)
        .bind(target)
        .execute(pool)
        .await
        .map(|_| ())
}

#[sqlx::test(migrations = false)]
async fn merged_into_names_another_removed_partner_of_the_same_company(pool: PgPool) {
    migrate_to(&pool, VALIDATE_VERSION).await;
    let farm = company(&pool, "11444777000161").await;
    let other = company(&pool, "11222333000181").await;
    let target = partner(&pool, farm, Seed::of("11444777000161")).await;
    let active = partner(&pool, farm, Seed::of("11444777000242")).await;
    let removed = partner(&pool, farm, Seed::of("11444777000323").removed()).await;
    let foreign = partner(&pool, other, Seed::of("11444777000161")).await;

    let still_active = merge_into(&pool, active, target).await.unwrap_err();
    let itself = merge_into(&pool, removed, removed).await.unwrap_err();
    let another_company = merge_into(&pool, removed, foreign).await.unwrap_err();

    assert_eq!(violation(still_active), check("partners_merged_into_check"));
    assert_eq!(violation(itself), check("partners_merged_into_check"));
    assert_eq!(
        violation(another_company),
        (
            "23503".to_string(),
            Some("partners_merged_into_fkey".to_string())
        )
    );
    merge_into(&pool, removed, target).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn merged_partners_are_indexed_by_company_and_target(pool: PgPool) {
    migrate_to(&pool, VALIDATE_VERSION).await;

    let definition: String =
        sqlx::query_scalar("SELECT pg_get_indexdef('party.partners_merged_into_idx'::regclass)")
            .fetch_one(&pool)
            .await
            .unwrap();

    assert!(
        definition.contains("(company_id, merged_into_partner_id)"),
        "{definition}"
    );
    assert!(
        definition.contains("merged_into_partner_id IS NOT NULL"),
        "{definition}"
    );
    assert!(!definition.contains("UNIQUE"), "{definition}");
}

#[sqlx::test(migrations = false)]
async fn the_merged_into_constraints_are_validated(pool: PgPool) {
    migrate_to(&pool, VALIDATE_VERSION).await;

    let constraints: Vec<(String, bool)> = sqlx::query_as(
        "SELECT conname::text, convalidated FROM pg_constraint
         WHERE conrelid = 'party.partners'::regclass AND conname LIKE 'partners_merged_into%'
         ORDER BY conname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(
        constraints,
        [
            ("partners_merged_into_check".to_string(), true),
            ("partners_merged_into_fkey".to_string(), true),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn the_down_files_undo_the_fill_and_the_up_file_redoes_it(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, Seed::of("52998224725").ie("123")).await;
    address(&pool, joao, None).await;
    partner(&pool, farm, Seed::of("11222333000181").removed()).await;
    migrate_all(&pool).await.unwrap();

    run_sql(&pool, VALIDATE_DOWN).await.unwrap();
    run_sql(&pool, DOWN).await.unwrap();

    assert!(!exists(&pool, "party.partner_documents").await);
    assert!(!exists(&pool, "party.partner_document_addresses").await);
    assert!(!exists(&pool, "party.partners_document_root_idx").await);
    assert!(!exists(&pool, "party.partners_merged_into_idx").await);
    let columns: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns
         WHERE table_schema = 'party' AND table_name = 'partners'
           AND column_name IN ('document_root', 'merged_into_partner_id')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(columns, 0);

    run_sql(&pool, UP).await.unwrap();
    assert_eq!(documents_of(&pool, joao).await.len(), 1);
    assert_eq!(count(&pool, "party.partner_documents").await, 2);
    assert_eq!(count(&pool, "party.partner_document_addresses").await, 1);
}

async fn refused_down(pool: &PgPool) -> String {
    run_sql(pool, DOWN).await.unwrap_err().to_string()
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_a_document_beyond_the_fill(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, Seed::of("52998224725").ie("123")).await;
    migrate_all(&pool).await.unwrap();
    insert_document(&pool, farm, joao, "52998224725", Some("456"), None, false)
        .await
        .unwrap();

    assert!(refused_down(&pool).await.contains("beyond the fill"));
    assert!(exists(&pool, "party.partner_documents").await);
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_a_unit_name(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    partner(&pool, farm, Seed::of("52998224725")).await;
    migrate_all(&pool).await.unwrap();
    sqlx::query("UPDATE party.partner_documents SET unit_name = 'Fazenda A'")
        .execute(&pool)
        .await
        .unwrap();

    assert!(refused_down(&pool).await.contains("beyond the fill"));
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_a_changed_document_address(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, Seed::of("52998224725")).await;
    address(&pool, joao, None).await;
    migrate_all(&pool).await.unwrap();
    sqlx::query("UPDATE party.partner_document_addresses SET street = 'Rua B'")
        .execute(&pool)
        .await
        .unwrap();

    assert!(refused_down(&pool).await.contains("beyond the fill"));
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_a_merged_partner(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let target = partner(&pool, farm, Seed::of("11444777000161")).await;
    let source = partner(&pool, farm, Seed::without_document("company").removed()).await;
    migrate_all(&pool).await.unwrap();
    merge_into(&pool, source, target).await.unwrap();

    assert!(refused_down(&pool).await.contains("beyond the fill"));
}

#[sqlx::test(migrations = false)]
async fn refuses_a_document_that_is_neither_a_cpf_nor_a_cnpj_and_changes_nothing(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let good = partner(&pool, farm, Seed::of("52998224725")).await;
    partner(&pool, farm, Seed::of("123456789012").removed()).await;

    let refused = migrate_all(&pool).await.unwrap_err().to_string();

    assert!(refused.contains("neither a CPF nor a CNPJ"), "{refused}");
    assert!(!exists(&pool, "party.partner_documents").await);
    assert_eq!(identity_before_fill(&pool, good).await, None);
}

#[sqlx::test(migrations = false)]
async fn fills_a_production_like_mix_and_keeps_partners_and_addresses_byte_identical(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let other = company(&pool, "11222333000181").await;
    let cpf = partner(&pool, farm, Seed::of("52998224725").ie("123")).await;
    let removed_cpf = partner(&pool, farm, Seed::of("52998224725").ie("123").removed()).await;
    let cnpj = partner(&pool, farm, Seed::of("11222333000181").ie("ISENTO")).await;
    let removed_cnpj = partner(&pool, farm, Seed::of("11222333000181").removed()).await;
    let no_address = partner(&pool, farm, Seed::of("11144477735")).await;
    let no_document = partner(&pool, farm, Seed::without_document("company")).await;
    let foreign = partner(&pool, other, Seed::of("52998224725").ie("123")).await;
    for id in [cpf, cnpj, removed_cpf, foreign] {
        address(&pool, id, Some("Sala 2")).await;
    }
    address(&pool, no_document, None).await;
    let partners_before = partners_snapshot(&pool).await;
    let addresses_before = addresses_snapshot(&pool).await;

    migrate_all(&pool).await.unwrap();

    assert_eq!(partners_snapshot(&pool).await, partners_before);
    assert_eq!(addresses_snapshot(&pool).await, addresses_before);
    assert_eq!(count(&pool, "party.partner_documents").await, 6);
    assert_eq!(count(&pool, "party.partner_document_addresses").await, 4);
    assert!(documents_of(&pool, no_document).await.is_empty());
    assert!(documents_of(&pool, no_address).await.len() == 1);
    assert!(document_address_of(&pool, no_address).await.is_empty());
    assert!(documents_of(&pool, removed_cnpj).await[0].5.is_some());
    assert!(documents_of(&pool, removed_cpf).await[0].5.is_some());
    assert!(documents_of(&pool, foreign).await[0].5.is_none());
}
