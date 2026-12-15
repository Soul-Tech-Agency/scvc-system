use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

const FILL_VERSION: i64 = 20261103120100;
const CREATE_UP: &str =
    include_str!("../../../migrations/20261103120000_create_partner_phones.up.sql");
const CREATE_DOWN: &str =
    include_str!("../../../migrations/20261103120000_create_partner_phones.down.sql");
const FILL_UP: &str = include_str!("../../../migrations/20261103120100_fill_partner_phones.up.sql");
const FILL_DOWN: &str =
    include_str!("../../../migrations/20261103120100_fill_partner_phones.down.sql");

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

async fn partner(
    pool: &PgPool,
    company_id: Uuid,
    phone: &str,
    document: &str,
    removed: bool,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.partners
           (id, company_id, name, normalized_name, phone, document, types, created_at, deleted_at)
         VALUES ($1, $2, 'João', 'joao', $3, $4, ARRAY['producer'], $5, $6)",
    )
    .bind(id)
    .bind(company_id)
    .bind(phone)
    .bind(document)
    .bind(at("2026-03-02T12:00:00Z"))
    .bind(removed.then(|| at("2026-04-01T12:00:00Z")))
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn add_phone(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
    position: i16,
    phone: &str,
    label: Option<&str>,
    is_main: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO party.partner_phones
           (id, company_id, partner_id, position, phone, label, is_main, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, now())",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(partner_id)
    .bind(position)
    .bind(phone)
    .bind(label)
    .bind(is_main)
    .execute(pool)
    .await
    .map(|_| ())
}

type PhoneRow = (Uuid, i16, String, Option<String>, bool, DateTime<Utc>);

async fn phones_of(pool: &PgPool, partner_id: Uuid) -> Vec<PhoneRow> {
    sqlx::query_as(
        "SELECT company_id, position, phone, label, is_main, created_at
         FROM party.partner_phones WHERE partner_id = $1 ORDER BY position",
    )
    .bind(partner_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn phone_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM party.partner_phones")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn table_exists(pool: &PgPool) -> bool {
    sqlx::query_scalar::<_, Option<String>>("SELECT to_regclass('party.partner_phones')::text")
        .fetch_one(pool)
        .await
        .unwrap()
        .is_some()
}

#[sqlx::test(migrations = false)]
async fn the_fill_gives_every_partner_its_phone_as_the_only_main_phone(pool: PgPool) {
    migrate_to(&pool, FILL_VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let other = company(&pool, "11222333000181").await;
    let seeded = [
        (farm, "+5514988887777", "52998224725", false),
        (farm, "+551432221111", "11144477735", false),
        (farm, "+12025550123", "12345678909", false),
        (farm, "+5514977776666", "39053344705", true),
        (other, "+5514988887777", "52998224725", false),
    ];
    let mut ids = Vec::new();
    for (company_id, phone, document, removed) in seeded {
        ids.push(partner(&pool, company_id, phone, document, removed).await);
    }

    sqlx::migrate!().run(&pool).await.unwrap();

    for (id, (company_id, phone, _, _)) in ids.iter().zip(seeded) {
        assert_eq!(
            phones_of(&pool, *id).await,
            [(
                company_id,
                1,
                phone.to_string(),
                None,
                true,
                at("2026-03-02T12:00:00Z")
            )],
            "{phone}"
        );
    }
    assert_eq!(phone_count(&pool).await, 5);

    run_sql(&pool, FILL_UP).await.unwrap();
    assert_eq!(phone_count(&pool).await, 5);
}

#[sqlx::test(migrations = false)]
async fn the_fill_on_an_empty_table_proves_zero_rows(pool: PgPool) {
    migrate_to(&pool, FILL_VERSION - 1).await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(phone_count(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_fill_aborts_and_changes_nothing_when_a_phone_is_not_e164(pool: PgPool) {
    migrate_to(&pool, FILL_VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    partner(&pool, farm, "+5514988887777", "52998224725", false).await;
    partner(&pool, farm, "14988887777", "11144477735", false).await;

    let refused = sqlx::migrate!().run(&pool).await.unwrap_err().to_string();

    assert!(refused.contains("1 phones that are not E.164"), "{refused}");
    assert_eq!(phone_count(&pool).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_fill_aborts_and_changes_nothing_when_a_main_phone_differs_from_the_partner(
    pool: PgPool,
) {
    migrate_to(&pool, FILL_VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, "+5514988887777", "52998224725", false).await;
    partner(&pool, farm, "+5514988887778", "11144477735", false).await;
    add_phone(&pool, farm, joao, 1, "+5514900000000", None, true)
        .await
        .unwrap();

    let refused = sqlx::migrate!().run(&pool).await.unwrap_err().to_string();

    assert!(refused.contains("fill check failed"), "{refused}");
    assert!(refused.contains("1 mismatched"), "{refused}");
    assert_eq!(phone_count(&pool).await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_fill_aborts_and_changes_nothing_when_a_partner_has_only_other_phones(pool: PgPool) {
    migrate_to(&pool, FILL_VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, "+5514988887777", "52998224725", false).await;
    add_phone(&pool, farm, joao, 2, "+5514900000000", None, false)
        .await
        .unwrap();

    let refused = sqlx::migrate!().run(&pool).await.unwrap_err().to_string();

    assert!(refused.contains("fill check failed"), "{refused}");
    assert!(refused.contains("1 without main"), "{refused}");
    assert_eq!(phone_count(&pool).await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_table_refuses_what_breaks_the_phone_rules(pool: PgPool) {
    migrate_to(&pool, FILL_VERSION).await;
    let farm = company(&pool, "11444777000161").await;
    let other = company(&pool, "11222333000181").await;
    let joao = partner(&pool, farm, "+5514988887771", "52998224725", false).await;
    let maria = partner(&pool, farm, "+5514988887771", "11144477735", false).await;
    let pedro = partner(&pool, other, "+5514988887771", "52998224725", false).await;
    let numbers = [
        "+5514988887771",
        "+5514988887772",
        "+5514988887773",
        "+5514988887774",
        "+5514988887775",
    ];
    for (index, number) in numbers.iter().enumerate() {
        let position = i16::try_from(index + 1).unwrap();
        add_phone(&pool, farm, joao, position, number, None, index == 0)
            .await
            .unwrap();
    }
    add_phone(
        &pool,
        farm,
        maria,
        1,
        "+5514988887771",
        Some("Celular"),
        true,
    )
    .await
    .unwrap();
    add_phone(&pool, other, pedro, 1, "+5514988887771", None, true)
        .await
        .unwrap();

    let refusals = [
        (farm, joao, 6, "+5514988887776", None, false, "position"),
        (farm, maria, 0, "+5514988887776", None, false, "position"),
        (
            farm,
            maria,
            1,
            "+5514988887776",
            None,
            false,
            "partner_phones_position_key",
        ),
        (
            farm,
            maria,
            2,
            "+5514988887776",
            None,
            true,
            "partner_phones_main_key",
        ),
        (
            farm,
            maria,
            2,
            "+5514988887771",
            None,
            false,
            "partner_phones_phone_key",
        ),
        (farm, maria, 2, "14988887776", None, false, "phone_check"),
        (farm, maria, 2, "+0514988887776", None, false, "phone_check"),
        (
            farm,
            maria,
            2,
            "+5514988887776",
            Some(""),
            false,
            "label_check",
        ),
        (
            farm,
            maria,
            2,
            "+5514988887776",
            Some(&"a".repeat(31)),
            false,
            "label_check",
        ),
        (
            farm,
            maria,
            2,
            "+5514988887776",
            Some("Casa\nRoça"),
            false,
            "label_check",
        ),
        (
            farm,
            maria,
            2,
            "+5514988887776",
            Some("Casa\u{202E}Roça"),
            false,
            "label_check",
        ),
        (
            farm,
            maria,
            2,
            "+5514988887776",
            Some("Casa\u{200B}Roça"),
            false,
            "label_check",
        ),
        (
            farm,
            maria,
            2,
            "+5514988887776",
            Some("Casa\u{FEFF}Roça"),
            false,
            "label_check",
        ),
        (
            farm,
            maria,
            2,
            "+5514988887776",
            Some("Casa\u{E0041}Roça"),
            false,
            "label_check",
        ),
        (
            other,
            maria,
            2,
            "+5514988887776",
            None,
            false,
            "partner_phones_partner_fkey",
        ),
        (
            farm,
            Uuid::now_v7(),
            1,
            "+5514988887776",
            None,
            true,
            "partner_phones_partner_fkey",
        ),
    ];
    for (company_id, partner_id, position, phone, label, is_main, constraint) in refusals {
        let error = add_phone(
            &pool, company_id, partner_id, position, phone, label, is_main,
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(error.contains(constraint), "{phone} {label:?}: {error}");
    }
    add_phone(
        &pool,
        farm,
        maria,
        2,
        "+5514988887776",
        Some(&"ã".repeat(30)),
        false,
    )
    .await
    .unwrap();

    sqlx::query("DELETE FROM party.partners WHERE id = $1")
        .bind(joao)
        .execute(&pool)
        .await
        .unwrap();
    assert!(phones_of(&pool, joao).await.is_empty());
    assert_eq!(phones_of(&pool, maria).await.len(), 2);
    assert_eq!(phones_of(&pool, pedro).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_down_files_undo_both_migrations_and_the_up_files_redo_them(pool: PgPool) {
    migrate_to(&pool, FILL_VERSION - 1).await;
    let farm = company(&pool, "11444777000161").await;
    let joao = partner(&pool, farm, "+5514988887777", "52998224725", false).await;
    sqlx::migrate!().run_to(FILL_VERSION, &pool).await.unwrap();

    run_sql(&pool, FILL_DOWN).await.unwrap();
    assert_eq!(phone_count(&pool).await, 0);
    run_sql(&pool, CREATE_DOWN).await.unwrap();
    assert!(!table_exists(&pool).await);
    let pair_index: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('party.partners_company_id_id_key')::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(pair_index, None);

    run_sql(&pool, CREATE_UP).await.unwrap();
    run_sql(&pool, FILL_UP).await.unwrap();
    assert_eq!(phones_of(&pool, joao).await.len(), 1);
    assert_eq!(phones_of(&pool, joao).await[0].2, "+5514988887777");
}
