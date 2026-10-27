use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const FILL_VERSION: i64 = 20261028000100;
const CONFIRMED: &str = "2026-10-20T10:05:00Z";

async fn migrate_before_fill(pool: &PgPool, with_audit: bool) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
    sqlx::migrate!()
        .run_to(FILL_VERSION - 1, pool)
        .await
        .unwrap();
    if with_audit {
        sqlx::raw_sql(
            "CREATE SCHEMA audit;
             CREATE TABLE audit.change_records (
               action TEXT NOT NULL, entity_id UUID NOT NULL, before JSONB, after JSONB,
               occurred_at TIMESTAMPTZ NOT NULL)",
        )
        .execute(pool)
        .await
        .unwrap();
    }
}

fn at(value: &str) -> DateTime<Utc> {
    value.parse().unwrap()
}

async fn user(
    pool: &PgPool,
    email: Option<&str>,
    email_proven: bool,
    phone: &str,
    confirmed: bool,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.users
           (id, name, email, email_proven_at, phone, document, confirmed_at, created_at)
         VALUES ($1, 'Ana', $2, $3, $4, substr($4, 4), $5, '2026-10-20T10:00:00Z')",
    )
    .bind(id)
    .bind(email)
    .bind(email_proven.then(|| at("2026-10-20T10:04:00Z")))
    .bind(phone)
    .bind(confirmed.then(|| at(CONFIRMED)))
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn audit(pool: &PgPool, action: &str, entity_id: Uuid, before: Option<Value>, after: Value) {
    sqlx::query(
        "INSERT INTO audit.change_records (action, entity_id, before, after, occurred_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(action)
    .bind(entity_id)
    .bind(before)
    .bind(after)
    .bind(at("2026-10-20T10:04:00Z"))
    .execute(pool)
    .await
    .unwrap();
}

async fn sign_up_try(pool: &PgPool, user_id: Uuid, channel: &str, destination: &str) {
    audit(
        pool,
        "auth.login_code.attempt",
        Uuid::now_v7(),
        None,
        json!({
            "user_id": user_id, "purpose": "sign_up", "channel": channel,
            "destination": destination, "used_at": null
        }),
    )
    .await;
}

type Stored = (
    Option<String>,
    Option<DateTime<Utc>>,
    String,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
);

async fn stored(pool: &PgPool, id: Uuid) -> Stored {
    sqlx::query_as(
        "SELECT email, email_proven_at, phone, confirmed_at, phone_proven_at
         FROM party.users WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn all(pool: &PgPool, ids: &[Uuid]) -> Vec<Stored> {
    let mut rows = Vec::new();
    for id in ids {
        rows.push(stored(pool, *id).await);
    }
    rows
}

async fn row_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM party.users")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn ac24_the_fill_proves_only_the_phones_a_code_a_contact_change_or_the_lack_of_a_proven_email_vouch_for(
    pool: PgPool,
) {
    migrate_before_fill(&pool, true).await;
    let by_email = user(&pool, Some("ana@example.com"), true, "+5514911111111", true).await;
    sign_up_try(&pool, by_email, "email", "ana@example.com").await;
    let by_whatsapp = user(
        &pool,
        Some("jose@example.com"),
        true,
        "+5514922222222",
        true,
    )
    .await;
    sign_up_try(&pool, by_whatsapp, "whatsapp", "+5514922222222").await;
    let phone_changed = user(
        &pool,
        Some("caio@example.com"),
        true,
        "+5514933333333",
        true,
    )
    .await;
    audit(
        &pool,
        "party.user.change_contact",
        phone_changed,
        Some(json!({ "email": "caio@example.com", "phone": "+5514900000000" })),
        json!({ "email": "caio@example.com", "phone": "+5514933333333" }),
    )
    .await;
    let email_changed = user(
        &pool,
        Some("nova@example.com"),
        true,
        "+5514944444444",
        true,
    )
    .await;
    audit(
        &pool,
        "party.user.change_contact",
        email_changed,
        Some(json!({ "email": "velha@example.com", "phone": "+5514944444444" })),
        json!({ "email": "nova@example.com", "phone": "+5514944444444" }),
    )
    .await;
    let unproven_email = user(
        &pool,
        Some("bia@example.com"),
        false,
        "+5514955555555",
        true,
    )
    .await;
    sign_up_try(&pool, unproven_email, "whatsapp", "+5514955555555").await;
    let no_email = user(&pool, None, false, "+5514966666666", true).await;
    sign_up_try(&pool, no_email, "whatsapp", "+5514966666666").await;
    let no_trace = user(
        &pool,
        Some("eva@example.com"),
        false,
        "+5514977777777",
        true,
    )
    .await;
    let pending = user(
        &pool,
        Some("lia@example.com"),
        false,
        "+5514988888888",
        false,
    )
    .await;
    let ids = [
        by_email,
        by_whatsapp,
        phone_changed,
        email_changed,
        unproven_email,
        no_email,
        no_trace,
        pending,
    ];
    let before = all(&pool, &ids).await;
    let rows_before = row_count(&pool).await;

    sqlx::migrate!().run(&pool).await.unwrap();

    let after = all(&pool, &ids).await;
    assert_eq!(row_count(&pool).await, rows_before);
    for (old, new) in before.iter().zip(&after) {
        assert_eq!(
            (&old.0, old.1, &old.2, old.3),
            (&new.0, new.1, &new.2, new.3)
        );
    }
    let proven: Vec<_> = after.iter().map(|row| row.4).collect();
    assert_eq!(
        proven,
        [
            None,
            Some(at("2026-10-20T10:04:00Z")),
            Some(at("2026-10-20T10:04:00Z")),
            None,
            Some(at("2026-10-20T10:04:00Z")),
            Some(at("2026-10-20T10:04:00Z")),
            Some(at(CONFIRMED)),
            None
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn the_fill_never_changes_a_phone_that_is_already_proven(pool: PgPool) {
    migrate_before_fill(&pool, true).await;
    let id = user(&pool, None, false, "+5514911111111", true).await;
    sqlx::query("UPDATE party.users SET phone_proven_at = '2026-10-19T08:00:00Z' WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(stored(&pool, id).await.4, Some(at("2026-10-19T08:00:00Z")));
}

#[sqlx::test(migrations = false)]
async fn without_the_audit_the_fill_keeps_only_the_phones_with_no_proven_email(pool: PgPool) {
    migrate_before_fill(&pool, false).await;
    let with_proven_email =
        user(&pool, Some("ana@example.com"), true, "+5514911111111", true).await;
    let with_unproven_email = user(
        &pool,
        Some("jose@example.com"),
        false,
        "+5514922222222",
        true,
    )
    .await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(stored(&pool, with_proven_email).await.4, None);
    assert_eq!(
        stored(&pool, with_unproven_email).await.4,
        Some(at(CONFIRMED))
    );
}

#[sqlx::test(migrations = false)]
async fn the_fill_runs_again_without_changes_and_its_down_leaves_the_data_and_the_column(
    pool: PgPool,
) {
    migrate_before_fill(&pool, true).await;
    let by_whatsapp = user(
        &pool,
        Some("jose@example.com"),
        true,
        "+5514922222222",
        true,
    )
    .await;
    sign_up_try(&pool, by_whatsapp, "whatsapp", "+5514922222222").await;
    let by_email = user(&pool, Some("ana@example.com"), true, "+5514911111111", true).await;
    let ids = [by_whatsapp, by_email];
    sqlx::migrate!().run(&pool).await.unwrap();
    let filled = all(&pool, &ids).await;

    sqlx::raw_sql(include_str!(
        "../../../migrations/20261028000100_fill_user_phone_proven_at.up.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(all(&pool, &ids).await, filled);

    sqlx::raw_sql(include_str!(
        "../../../migrations/20261028000100_fill_user_phone_proven_at.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(all(&pool, &ids).await, filled);

    sqlx::raw_sql(include_str!(
        "../../../migrations/20261028000000_add_user_phone_proof.down.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../migrations/20261028000000_add_user_phone_proof.up.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../migrations/20261028000100_fill_user_phone_proven_at.up.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(all(&pool, &ids).await, filled);
}
