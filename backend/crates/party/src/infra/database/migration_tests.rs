use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const FILL_VERSION: i64 = 20261027120100;

async fn migrate_before_fill(pool: &PgPool) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
    sqlx::migrate!()
        .run_to(FILL_VERSION - 1, pool)
        .await
        .unwrap();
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

fn at(value: &str) -> DateTime<Utc> {
    value.parse().unwrap()
}

async fn user(pool: &PgPool, email: Option<&str>, phone: &str, confirmed_at: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO party.users (id, name, email, phone, document, confirmed_at, created_at)
         VALUES ($1, 'Ana', $2, $3, substr($3, 4), $4, '2026-10-20T10:00:00Z')",
    )
    .bind(id)
    .bind(email)
    .bind(phone)
    .bind(at(confirmed_at))
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn audit(
    pool: &PgPool,
    action: &str,
    entity_id: Uuid,
    before: Option<Value>,
    after: Value,
    occurred_at: &str,
) {
    sqlx::query(
        "INSERT INTO audit.change_records (action, entity_id, before, after, occurred_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(action)
    .bind(entity_id)
    .bind(before)
    .bind(after)
    .bind(at(occurred_at))
    .execute(pool)
    .await
    .unwrap();
}

async fn sign_up_try(
    pool: &PgPool,
    user_id: Uuid,
    channel: &str,
    destination: &str,
    occurred_at: &str,
) {
    audit(
        pool,
        "auth.login_code.attempt",
        Uuid::now_v7(),
        None,
        json!({
            "user_id": user_id, "purpose": "sign_up", "channel": channel,
            "destination": destination, "used_at": null
        }),
        occurred_at,
    )
    .await;
}

async fn stored(
    pool: &PgPool,
    id: Uuid,
) -> (
    Option<String>,
    String,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
) {
    sqlx::query_as(
        "SELECT email, phone, confirmed_at, email_proven_at FROM party.users WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn ac17_the_fill_proves_only_the_emails_a_code_or_a_contact_change_proved(pool: PgPool) {
    migrate_before_fill(&pool).await;
    let confirmed = "2026-10-20T10:05:00Z";
    let by_email = user(&pool, Some("ana@example.com"), "+5514911111111", confirmed).await;
    sign_up_try(
        &pool,
        by_email,
        "email",
        "ana@example.com",
        "2026-10-20T10:04:00Z",
    )
    .await;
    let by_whatsapp = user(&pool, Some("jose@example.com"), "+5514922222222", confirmed).await;
    sign_up_try(
        &pool,
        by_whatsapp,
        "whatsapp",
        "+5514922222222",
        "2026-10-20T10:04:00Z",
    )
    .await;
    let last_try_whatsapp = user(&pool, Some("bia@example.com"), "+5514933333333", confirmed).await;
    sign_up_try(
        &pool,
        last_try_whatsapp,
        "email",
        "bia@example.com",
        "2026-10-20T10:01:00Z",
    )
    .await;
    sign_up_try(
        &pool,
        last_try_whatsapp,
        "whatsapp",
        "+5514933333333",
        "2026-10-20T10:04:00Z",
    )
    .await;
    let changed = user(&pool, Some("nova@example.com"), "+5514944444444", confirmed).await;
    sign_up_try(
        &pool,
        changed,
        "whatsapp",
        "+5514944444444",
        "2026-10-20T10:04:00Z",
    )
    .await;
    audit(
        &pool,
        "party.user.change_contact",
        changed,
        Some(json!({ "email": "velha@example.com" })),
        json!({ "email": "nova@example.com" }),
        "2026-10-21T09:00:00Z",
    )
    .await;
    let phone_changed = user(&pool, Some("caio@example.com"), "+5514955555555", confirmed).await;
    audit(
        &pool,
        "party.user.change_contact",
        phone_changed,
        Some(json!({ "email": "caio@example.com", "phone": "+5514900000000" })),
        json!({ "email": "caio@example.com", "phone": "+5514955555555" }),
        "2026-10-21T09:00:00Z",
    )
    .await;
    let no_email = user(&pool, None, "+5514966666666", confirmed).await;
    sign_up_try(
        &pool,
        no_email,
        "whatsapp",
        "+5514966666666",
        "2026-10-20T10:04:00Z",
    )
    .await;
    let before: Vec<_> = stored_all(
        &pool,
        [
            by_email,
            by_whatsapp,
            last_try_whatsapp,
            changed,
            phone_changed,
            no_email,
        ],
    )
    .await;

    sqlx::migrate!().run(&pool).await.unwrap();

    let after: Vec<_> = stored_all(
        &pool,
        [
            by_email,
            by_whatsapp,
            last_try_whatsapp,
            changed,
            phone_changed,
            no_email,
        ],
    )
    .await;
    for (old, new) in before.iter().zip(&after) {
        assert_eq!((&old.0, &old.1, old.2), (&new.0, &new.1, new.2));
    }
    let proven: Vec<_> = after.iter().map(|row| row.3).collect();
    assert_eq!(
        proven,
        [
            Some(at("2026-10-20T10:04:00Z")),
            None,
            None,
            Some(at("2026-10-21T09:00:00Z")),
            None,
            None
        ]
    );
}

async fn stored_all(
    pool: &PgPool,
    ids: [Uuid; 6],
) -> Vec<(
    Option<String>,
    String,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
)> {
    let mut rows = Vec::new();
    for id in ids {
        rows.push(stored(pool, id).await);
    }
    rows
}

#[sqlx::test(migrations = false)]
async fn without_the_audit_records_the_fill_changes_nothing(pool: PgPool) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(&pool).await.unwrap();
    sqlx::migrate!()
        .run_to(FILL_VERSION - 1, &pool)
        .await
        .unwrap();
    let id = user(
        &pool,
        Some("ana@example.com"),
        "+5514911111111",
        "2026-10-20T10:05:00Z",
    )
    .await;

    sqlx::migrate!().run(&pool).await.unwrap();

    assert_eq!(stored(&pool, id).await.3, None);
}
