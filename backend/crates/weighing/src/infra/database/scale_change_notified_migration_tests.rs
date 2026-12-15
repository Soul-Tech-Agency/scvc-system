use sqlx::PgPool;

const VERSION: i64 = 20261215120000;
const UP: &str =
    include_str!("../../../migrations/20261215120000_add_scale_change_notified_at.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20261215120000_add_scale_change_notified_at.down.sql");

async fn migrate_to(pool: &PgPool, version: i64) {
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(pool).await.unwrap();
    sqlx::migrate!().run_to(version, pool).await.unwrap();
}

async fn run_sql(pool: &PgPool, sql: &str) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

async fn column(pool: &PgPool) -> Option<(String, String)> {
    sqlx::query_as(
        "SELECT data_type, is_nullable FROM information_schema.columns
         WHERE table_schema = 'weighing' AND table_name = 'ticket_scale_changes'
           AND column_name = 'notified_at'",
    )
    .fetch_optional(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_notified_at_column_is_added_nullable_and_the_down_drops_it(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;
    assert_eq!(column(&pool).await, None);

    run_sql(&pool, UP).await;
    assert_eq!(
        column(&pool).await,
        Some(("timestamp with time zone".to_string(), "YES".to_string()))
    );

    run_sql(&pool, DOWN).await;
    assert_eq!(column(&pool).await, None);

    run_sql(&pool, UP).await;
    assert!(column(&pool).await.is_some());
}
