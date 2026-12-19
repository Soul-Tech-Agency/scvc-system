use std::collections::BTreeSet;

use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::contention;
use sqlx::PgConnection;
use uuid::Uuid;

const LOCK_TIMEOUT: &str = "5s";

pub fn period_key(company_id: Uuid, month: NaiveDate) -> String {
    format!("period:{company_id}:{}", month.format("%Y-%m"))
}

pub async fn share_periods(
    conn: &mut PgConnection,
    periods: &[(Uuid, NaiveDate)],
) -> Result<(), RepositoryError> {
    let keys: BTreeSet<String> = periods
        .iter()
        .map(|(company_id, month)| period_key(*company_id, *month))
        .collect();
    let previous: String = sqlx::query_scalar("SELECT current_setting('lock_timeout')")
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query("SELECT set_config('lock_timeout', $1, true)")
        .bind(LOCK_TIMEOUT)
        .execute(&mut *conn)
        .await?;
    for key in &keys {
        sqlx::query("SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))")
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
    use super::*;

    #[test]
    fn builds_the_kernel_key_of_a_company_month() {
        let company_id = Uuid::parse_str("0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b").unwrap();
        let month = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        assert_eq!(
            period_key(company_id, month),
            "period:0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b:2026-01"
        );
    }
}
