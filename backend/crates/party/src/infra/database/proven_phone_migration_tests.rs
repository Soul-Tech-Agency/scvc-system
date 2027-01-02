use chrono::Utc;
use sqlx::PgPool;
use uuid::Uuid;

const BEFORE: i64 = 20261231090000;
const PHONE: &str = "+5514999999999";
const SNAPSHOT: &str = "SELECT string_agg(to_jsonb(u)::text, ',' ORDER BY id) FROM party.users u";

async fn insert(
    pool: &PgPool,
    document: &str,
    phone: &str,
    confirmed: bool,
    proven: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO party.users
           (id, name, email, email_proven_at, phone, phone_proven_at, document, confirmed_at,
            created_at)
         VALUES ($1, 'Ana', $2, $3, $4, $5, $6, $7, now())",
    )
    .bind(Uuid::now_v7())
    .bind(format!("{document}@example.com"))
    .bind((confirmed && !proven).then(Utc::now))
    .bind(phone)
    .bind(proven.then(Utc::now))
    .bind(document)
    .bind(confirmed.then(Utc::now))
    .execute(pool)
    .await
    .map(|_| ())
}

async fn snapshot(pool: &PgPool) -> String {
    sqlx::query_scalar(SNAPSHOT).fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_phone_index_migration_keeps_every_row_and_goes_back_only_without_repeated_phones(
    pool: PgPool,
) {
    let migrator = sqlx::migrate!();
    migrator.run_to(BEFORE, &pool).await.unwrap();
    for (document, phone, confirmed, proven) in [
        ("52998224725", PHONE, true, false),
        ("11144477735", "+5514988888888", true, true),
        ("39053344705", "+5514977777777", false, false),
    ] {
        insert(&pool, document, phone, confirmed, proven)
            .await
            .unwrap();
    }
    let twin = "12345678909";
    assert!(insert(&pool, twin, PHONE, true, true).await.is_err());
    let before = snapshot(&pool).await;

    migrator.run(&pool).await.unwrap();

    assert_eq!(snapshot(&pool).await, before);
    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT indexname::text FROM pg_indexes
         WHERE schemaname = 'party' AND tablename = 'users' AND indexdef LIKE '%(phone)%'
         ORDER BY indexname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(indexes, ["users_phone_idx", "users_proven_phone_key"]);
    insert(&pool, twin, PHONE, true, true).await.unwrap();
    assert!(
        insert(&pool, "98765432100", PHONE, true, true)
            .await
            .is_err()
    );
    let repeated = snapshot(&pool).await;

    assert!(migrator.undo(&pool, BEFORE).await.is_err());
    assert_eq!(snapshot(&pool).await, repeated);

    sqlx::query("DELETE FROM party.users WHERE document = $1")
        .bind(twin)
        .execute(&pool)
        .await
        .unwrap();
    migrator.undo(&pool, BEFORE).await.unwrap();
    assert_eq!(snapshot(&pool).await, before);
    assert!(insert(&pool, twin, PHONE, true, true).await.is_err());
}
