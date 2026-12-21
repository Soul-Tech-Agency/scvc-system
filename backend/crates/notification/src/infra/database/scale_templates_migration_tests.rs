use sqlx::PgPool;
use uuid::Uuid;

const VERSION: i64 = 20261214120000;
const DOWN: &str =
    include_str!("../../../migrations/20261214120000_add_scale_removal_templates.down.sql");
const UP: &str =
    include_str!("../../../migrations/20261214120000_add_scale_removal_templates.up.sql");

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
async fn the_scale_templates_are_refused_before_the_migration_and_accepted_after(pool: PgPool) {
    migrate_to(&pool, VERSION - 1).await;

    assert!(
        insert(&pool, "scale_auto_reversal_cap_reached")
            .await
            .is_err()
    );
    assert!(insert(&pool, "scale_auto_reversals_summary").await.is_err());

    run_sql(&pool, UP).await.unwrap();

    insert(&pool, "scale_auto_reversal_cap_reached")
        .await
        .unwrap();
    insert(&pool, "scale_auto_reversals_summary").await.unwrap();
    insert(&pool, "ticket_removed_at_scale").await.unwrap();
    assert!(insert(&pool, "unknown_template").await.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_down_reverts_the_check_when_no_scale_notice_was_sent(pool: PgPool) {
    migrate_to(&pool, VERSION).await;
    insert(&pool, "ticket_removed_at_scale").await.unwrap();

    run_sql(&pool, DOWN).await.unwrap();

    assert!(
        insert(&pool, "scale_auto_reversal_cap_reached")
            .await
            .is_err()
    );
    assert!(insert(&pool, "scale_auto_reversals_summary").await.is_err());
    insert(&pool, "ticket_removed_at_scale").await.unwrap();
    run_sql(&pool, UP).await.unwrap();
    insert(&pool, "scale_auto_reversals_summary").await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_when_a_cap_notice_was_sent(pool: PgPool) {
    migrate_to(&pool, VERSION).await;
    insert(&pool, "scale_auto_reversal_cap_reached")
        .await
        .unwrap();

    let result = run_sql(&pool, DOWN).await;

    assert!(result.is_err());
    insert(&pool, "scale_auto_reversals_summary").await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_when_a_summary_was_sent(pool: PgPool) {
    migrate_to(&pool, VERSION).await;
    insert(&pool, "scale_auto_reversals_summary").await.unwrap();

    let result = run_sql(&pool, DOWN).await;

    assert!(result.is_err());
}
