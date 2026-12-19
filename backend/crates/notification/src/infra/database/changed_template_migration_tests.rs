use sqlx::PgPool;
use uuid::Uuid;

const VERSION: i64 = 20261215120000;
const DOWN: &str = include_str!(
    "../../../migrations/20261215120000_add_ticket_changed_at_scale_template.down.sql"
);
const UP: &str =
    include_str!("../../../migrations/20261215120000_add_ticket_changed_at_scale_template.up.sql");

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

async fn insert(pool: &PgPool, template: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO notification.deliveries
           (id, event_id, user_id, channel, destination, template, sent_at)
         VALUES ($1, $2, $3, 'whatsapp', '+5514999999999', $4, now())",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .bind(template)
    .execute(pool)
    .await
    .map(|_| ())
}

#[sqlx::test(migrations = false)]
async fn the_changed_template_is_refused_before_the_migration_and_accepted_after(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;

    assert!(insert(&pool, "ticket_changed_at_scale").await.is_err());

    run_sql(&pool, UP).await.unwrap();

    insert(&pool, "ticket_changed_at_scale").await.unwrap();
    insert(&pool, "scale_auto_reversals_summary").await.unwrap();
    assert!(insert(&pool, "unknown_template").await.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_down_reverts_the_check_when_no_change_notice_was_sent(pool: PgPool) {
    migrate_to(&pool, VERSION).await;
    insert(&pool, "scale_auto_reversals_summary").await.unwrap();

    run_sql(&pool, DOWN).await.unwrap();

    assert!(insert(&pool, "ticket_changed_at_scale").await.is_err());
    insert(&pool, "scale_auto_reversals_summary").await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_when_a_change_notice_was_sent(pool: PgPool) {
    migrate_to(&pool, VERSION).await;
    insert(&pool, "ticket_changed_at_scale").await.unwrap();

    assert!(run_sql(&pool, DOWN).await.is_err());
}
