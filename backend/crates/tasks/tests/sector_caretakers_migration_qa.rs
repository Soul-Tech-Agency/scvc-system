//! Independent QA (Gabarito) of tasks M `20261110100000_add_sector_caretakers` (ADR 0021 Erratum 2 / E4).
#![allow(clippy::unwrap_used)]

use sqlx::PgPool;
use uuid::Uuid;

const VERSION: i64 = 20_261_110_100_000;
const DOWN: &str = include_str!("../migrations/20261110100000_add_sector_caretakers.down.sql");
const UP: &str = include_str!("../migrations/20261110100000_add_sector_caretakers.up.sql");

async fn up(pool: &PgPool) {
    tasks::migrate(pool).await.unwrap();
}

async fn down(pool: &PgPool) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(DOWN).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM tasks._sqlx_migrations WHERE version = $1")
        .bind(VERSION)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

fn sqlstate(err: &sqlx::Error) -> String {
    err.as_database_error()
        .and_then(|e| e.code().map(|c| c.to_string()))
        .unwrap_or_default()
}

async fn flag(pool: &PgPool, sql: &'static str) -> bool {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

async fn has_partner_column(pool: &PgPool) -> bool {
    flag(pool, "SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema='tasks' AND table_name='sector_caretakers' AND column_name='partner_id')").await
}

async fn has_pkey(pool: &PgPool) -> bool {
    flag(pool, "SELECT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid='tasks.sector_caretakers'::regclass AND contype='p')").await
}

async fn sector(pool: &PgPool) -> Uuid {
    let (area, sector, company) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "INSERT INTO tasks.areas (id, company_id, name, created_at) VALUES ($1,$2,'a',now())",
    )
    .bind(area)
    .bind(company)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO tasks.sectors (id, company_id, area_id, name, frequency_days, created_at, version) VALUES ($1,$2,$3,'s',7,now(),0)")
        .bind(sector).bind(company).bind(area).execute(pool).await.unwrap();
    sector
}

async fn caretaker(
    pool: &PgPool,
    sector: Uuid,
    position: i16,
    user: Option<Uuid>,
    partner: Option<Uuid>,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO tasks.sector_caretakers (sector_id, position, user_id, partner_id) VALUES ($1,$2,$3,$4)")
        .bind(sector).bind(position).bind(user).bind(partner).execute(pool).await.map(|_| ())
}

async fn count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM tasks.sector_caretakers")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn fresh_up_has_the_nullable_columns_the_indexes_and_no_primary_key(pool: PgPool) {
    up(&pool).await;
    assert!(has_partner_column(&pool).await);
    assert!(!has_pkey(&pool).await);
    assert!(flag(&pool, "SELECT is_nullable='YES' FROM information_schema.columns WHERE table_schema='tasks' AND table_name='sector_caretakers' AND column_name='user_id'").await);
    // the sector_id-prefixed unique is NOT partial (DBA F1); the partner ones are partial
    assert!(flag(&pool, "SELECT NOT EXISTS (SELECT 1 FROM pg_indexes WHERE indexname='sector_caretakers_sector_user_key' AND indexdef LIKE '%WHERE%')").await);
    assert!(flag(&pool, "SELECT (SELECT count(*) FROM pg_indexes WHERE indexname IN ('sector_caretakers_sector_partner_key','sector_caretakers_partner_id_idx') AND indexdef LIKE '%WHERE%') = 2").await);
}

#[sqlx::test(migrations = false)]
async fn the_one_person_check_and_the_uniques_hold(pool: PgPool) {
    up(&pool).await;
    let s = sector(&pool).await;
    let (u, p1, p2) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    caretaker(&pool, s, 0, Some(u), None).await.unwrap();
    caretaker(&pool, s, 1, None, Some(p1)).await.unwrap();
    caretaker(&pool, s, 2, None, Some(p2)).await.unwrap(); // two employees coexist (NULL user_ids are distinct)
    assert_eq!(
        sqlstate(
            &caretaker(&pool, s, 3, Some(Uuid::now_v7()), Some(Uuid::now_v7()))
                .await
                .unwrap_err()
        ),
        "23514",
        "both"
    );
    assert_eq!(
        sqlstate(&caretaker(&pool, s, 3, None, None).await.unwrap_err()),
        "23514",
        "neither"
    );
    assert_eq!(
        sqlstate(&caretaker(&pool, s, 3, Some(u), None).await.unwrap_err()),
        "23505",
        "same member twice"
    );
    assert_eq!(
        sqlstate(&caretaker(&pool, s, 3, None, Some(p1)).await.unwrap_err()),
        "23505",
        "same employee twice"
    );
    // the same person may care for another sector
    let other = sector(&pool).await;
    caretaker(&pool, other, 0, Some(u), None).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn up_down_up_keeps_member_rows_and_order(pool: PgPool) {
    up(&pool).await;
    let s = sector(&pool).await;
    let users: Vec<Uuid> = (0..3).map(|_| Uuid::now_v7()).collect();
    for (i, u) in users.iter().enumerate() {
        caretaker(&pool, s, i as i16, Some(*u), None).await.unwrap();
    }
    down(&pool).await.unwrap();
    assert!(!has_partner_column(&pool).await);
    assert!(
        has_pkey(&pool).await,
        "primary key (sector_id, user_id) restored"
    );
    assert_eq!(count(&pool).await, 3);
    let dup = sqlx::query(
        "INSERT INTO tasks.sector_caretakers (sector_id, position, user_id) VALUES ($1, 9, $2)",
    )
    .bind(s)
    .bind(users[0])
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        sqlstate(&dup),
        "23505",
        "the restored primary key refuses a repeat"
    );
    up(&pool).await;
    assert!(has_partner_column(&pool).await);
    assert!(!has_pkey(&pool).await);
    let order: Vec<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM tasks.sector_caretakers WHERE sector_id=$1 ORDER BY position",
    )
    .bind(s)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(order, users, "same rows, same order");
    let partners: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks.sector_caretakers WHERE partner_id IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(partners, 0, "nothing invented");
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_while_an_employee_caretaker_exists_and_changes_nothing(pool: PgPool) {
    up(&pool).await;
    let s = sector(&pool).await;
    caretaker(&pool, s, 0, Some(Uuid::now_v7()), None)
        .await
        .unwrap();
    caretaker(&pool, s, 1, None, Some(Uuid::now_v7()))
        .await
        .unwrap();
    let err = down(&pool).await.unwrap_err();
    assert_eq!(sqlstate(&err), "P0001");
    assert!(has_partner_column(&pool).await);
    assert!(!has_pkey(&pool).await);
    assert_eq!(count(&pool).await, 2);
    // the history row stays (the delete was rolled back with the failed down)
    let applied: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks._sqlx_migrations WHERE version=$1")
            .bind(VERSION)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(applied, 1);
    // after the employee row is gone the down works
    sqlx::query("DELETE FROM tasks.sector_caretakers WHERE partner_id IS NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    down(&pool).await.unwrap();
    assert_eq!(count(&pool).await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_up_sql_is_not_idempotent_but_a_second_run_fails_cleanly(pool: PgPool) {
    up(&pool).await;
    let s = sector(&pool).await;
    caretaker(&pool, s, 0, Some(Uuid::now_v7()), None)
        .await
        .unwrap();
    let err = sqlx::raw_sql(UP).execute(&pool).await.unwrap_err();
    assert_eq!(
        sqlstate(&err),
        "42701",
        "duplicate column, nothing half-applied"
    );
    assert_eq!(count(&pool).await, 1);
}
