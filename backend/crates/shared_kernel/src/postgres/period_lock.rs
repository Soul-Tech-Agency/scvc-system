use std::collections::BTreeSet;

use chrono::NaiveDate;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::RepositoryError;
use crate::postgres::contention;

const LOCK_TIMEOUT: &str = "5s";

/// ADR 0045 D1: the advisory lock key of company `company_id`'s month `month`
/// (`period:<uuid>:<yyyy-mm>`). `month` is the 1st of the month in Brasília; only its
/// year and month are used. `finance.period_key` in SQL gives the same text.
pub fn period_key(company_id: Uuid, month: NaiveDate) -> String {
    format!("period:{company_id}:{}", month.format("%Y-%m"))
}

/// ADR 0045 D1 and R2.7: takes the shared transaction-level lock of each period, deduplicated
/// and in the global order (the keys sorted as strings), with a 5 s `lock_timeout` restored
/// afterwards. Call it inside a READ COMMITTED transaction, before any other lock. A timeout or
/// a deadlock is `RepositoryError::Conflict(CONTENTION)`.
pub async fn share_periods(
    conn: &mut PgConnection,
    periods: &[(Uuid, NaiveDate)],
) -> Result<(), RepositoryError> {
    take(
        conn,
        periods,
        "SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))",
    )
    .await
}

/// ADR 0045 D1 and R2.7: the exclusive form of `share_periods`, for a close or a reopen.
pub async fn hold_periods(
    conn: &mut PgConnection,
    periods: &[(Uuid, NaiveDate)],
) -> Result<(), RepositoryError> {
    take(
        conn,
        periods,
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
    )
    .await
}

fn lock_order(periods: &[(Uuid, NaiveDate)]) -> BTreeSet<String> {
    periods
        .iter()
        .map(|(company_id, month)| period_key(*company_id, *month))
        .collect()
}

async fn take(
    conn: &mut PgConnection,
    periods: &[(Uuid, NaiveDate)],
    lock: &'static str,
) -> Result<(), RepositoryError> {
    let keys = lock_order(periods);
    if keys.is_empty() {
        return Ok(());
    }

    let previous: String = sqlx::query_scalar("SELECT current_setting('lock_timeout')")
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query("SELECT set_config('lock_timeout', $1, true)")
        .bind(LOCK_TIMEOUT)
        .execute(&mut *conn)
        .await?;
    for key in &keys {
        sqlx::query(lock)
            .bind(key)
            .execute(&mut *conn)
            .await
            .map_err(|error| contention(error.into()))?;
    }
    sqlx::query("SELECT set_config('lock_timeout', $1, true)")
        .bind(previous)
        .execute(&mut *conn)
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::{Connection, PgPool};

    use super::*;
    use crate::postgres::CONTENTION;

    fn month(year: i32, month: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, 1).unwrap()
    }

    fn company() -> Uuid {
        Uuid::parse_str("0190A1B2-C3D4-7E5F-8A9B-0C1D2E3F4A5B").unwrap()
    }

    async fn try_lock(pool: &PgPool, key: &str, exclusive: bool) -> bool {
        let function = if exclusive {
            "SELECT pg_try_advisory_lock(hashtextextended($1, 0))"
        } else {
            "SELECT pg_try_advisory_lock_shared(hashtextextended($1, 0))"
        };
        let mut conn = pool.acquire().await.unwrap();
        let got: bool = sqlx::query_scalar(function)
            .bind(key)
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        sqlx::query("SELECT pg_advisory_unlock_all()")
            .execute(&mut *conn)
            .await
            .unwrap();
        got
    }

    #[test]
    fn the_key_is_the_lowercase_company_and_the_year_month() {
        assert_eq!(
            period_key(company(), month(2026, 10)),
            "period:0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b:2026-10"
        );
    }

    #[test]
    fn the_key_pads_the_month_and_follows_the_turn_of_a_year() {
        assert_eq!(
            period_key(Uuid::nil(), month(2026, 12)),
            "period:00000000-0000-0000-0000-000000000000:2026-12"
        );
        assert_eq!(
            period_key(Uuid::nil(), month(2027, 1)),
            "period:00000000-0000-0000-0000-000000000000:2027-01"
        );
    }

    #[test]
    fn the_key_uses_only_the_year_and_month_of_the_date() {
        let mid_month = NaiveDate::from_ymd_opt(2026, 10, 31).unwrap();

        assert_eq!(
            period_key(company(), mid_month),
            period_key(company(), month(2026, 10))
        );
    }

    #[test]
    fn the_lock_order_has_each_key_once_sorted_as_strings() {
        let later = Uuid::parse_str("ffffffff-0000-7000-8000-000000000000").unwrap();
        let periods = [
            (later, month(2026, 1)),
            (company(), month(2026, 11)),
            (company(), month(2026, 10)),
            (company(), month(2026, 11)),
        ];

        let keys: Vec<String> = lock_order(&periods).into_iter().collect();

        assert_eq!(
            keys,
            [
                period_key(company(), month(2026, 10)),
                period_key(company(), month(2026, 11)),
                period_key(later, month(2026, 1)),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn sharing_a_period_lets_others_share_it_but_not_hold_it(pool: PgPool) {
        let key = period_key(company(), month(2026, 10));
        let mut conn = pool.acquire().await.unwrap();
        let mut tx = conn.begin().await.unwrap();

        share_periods(&mut tx, &[(company(), month(2026, 10))])
            .await
            .unwrap();

        assert!(try_lock(&pool, &key, false).await);
        assert!(!try_lock(&pool, &key, true).await);
        tx.rollback().await.unwrap();
        assert!(try_lock(&pool, &key, true).await);
    }

    #[sqlx::test(migrations = false)]
    async fn holding_a_period_keeps_every_other_lock_out(pool: PgPool) {
        let key = period_key(company(), month(2026, 10));
        let mut conn = pool.acquire().await.unwrap();
        let mut tx = conn.begin().await.unwrap();

        hold_periods(&mut tx, &[(company(), month(2026, 10))])
            .await
            .unwrap();

        assert!(!try_lock(&pool, &key, false).await);
        assert!(!try_lock(&pool, &key, true).await);
        tx.commit().await.unwrap();
        assert!(try_lock(&pool, &key, true).await);
    }

    #[sqlx::test(migrations = false)]
    async fn every_distinct_period_asked_is_locked(pool: PgPool) {
        let other = Uuid::now_v7();
        let periods = [
            (company(), month(2026, 11)),
            (other, month(2026, 10)),
            (company(), month(2026, 11)),
            (company(), month(2026, 10)),
        ];
        let mut conn = pool.acquire().await.unwrap();
        let mut tx = conn.begin().await.unwrap();

        hold_periods(&mut tx, &periods).await.unwrap();

        let held: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_catalog.pg_locks
             WHERE locktype = 'advisory' AND pid = pg_backend_pid()",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(held, 3);
        for (company_id, month) in periods {
            assert!(!try_lock(&pool, &period_key(company_id, month), false).await);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn no_period_takes_no_lock_and_keeps_the_timeout(pool: PgPool) {
        let mut conn = pool.acquire().await.unwrap();
        let mut tx = conn.begin().await.unwrap();
        sqlx::query("SET LOCAL lock_timeout = '7s'")
            .execute(&mut *tx)
            .await
            .unwrap();

        share_periods(&mut tx, &[]).await.unwrap();

        let held: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_catalog.pg_locks
             WHERE locktype = 'advisory' AND pid = pg_backend_pid()",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        let timeout: String = sqlx::query_scalar("SELECT current_setting('lock_timeout')")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(held, 0);
        assert_eq!(timeout, "7s");
    }

    #[sqlx::test(migrations = false)]
    async fn the_transaction_keeps_its_own_lock_timeout_after_the_locks(pool: PgPool) {
        let mut conn = pool.acquire().await.unwrap();
        let mut tx = conn.begin().await.unwrap();
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await
            .unwrap();

        share_periods(&mut tx, &[(company(), month(2026, 10))])
            .await
            .unwrap();
        hold_periods(&mut tx, &[(company(), month(2026, 11))])
            .await
            .unwrap();

        let timeout: String = sqlx::query_scalar("SELECT current_setting('lock_timeout')")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(timeout, "10s");
    }

    #[sqlx::test(migrations = false)]
    async fn a_period_held_elsewhere_past_the_timeout_is_contention(pool: PgPool) {
        let mut closer = pool.acquire().await.unwrap();
        let mut closing = closer.begin().await.unwrap();
        hold_periods(&mut closing, &[(company(), month(2026, 10))])
            .await
            .unwrap();
        let mut writer = pool.acquire().await.unwrap();
        let mut writing = writer.begin().await.unwrap();

        let error = share_periods(&mut writing, &[(company(), month(2026, 10))])
            .await
            .unwrap_err();

        assert!(matches!(error, RepositoryError::Conflict(code) if code == CONTENTION));
        closing.rollback().await.unwrap();
    }
}
