//! ADR 0020 D3-1 step 3 / D4-2: fills `finance.installments.company_id` from the title, as a
//! job outside any migration. Keyset by `(title_id, number)`, one transaction per batch, a pause
//! between batches; idempotent (`company_id IS NULL`), so it can be stopped and run again. The
//! WAL or replica lag check belongs to whoever runs it (DevOps, with the DBA's threshold).

use std::time::Duration;

use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InstallmentBackfill {
    pub batches: u64,
    pub updated: u64,
    /// The gate before the contract step: it must be 0.
    pub left_without_company: i64,
}

pub async fn installments_without_company(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM finance.installments WHERE company_id IS NULL")
        .fetch_one(pool)
        .await
}

pub async fn backfill_installment_companies(
    pool: &PgPool,
    batch_size: i64,
    pause: Duration,
) -> Result<InstallmentBackfill, sqlx::Error> {
    let mut report = InstallmentBackfill::default();
    let mut after = (Uuid::nil(), 0_i16);
    loop {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let (last_title, last_number, updated): (Option<Uuid>, Option<i16>, i64) = sqlx::query_as(
            "WITH batch AS (
                   SELECT title_id, number FROM finance.installments
                   WHERE (title_id, number) > ($1, $2)
                   ORDER BY title_id, number
                   LIMIT $3
                 ), updated AS (
                   UPDATE finance.installments i SET company_id = t.company_id
                   FROM batch b, finance.titles t
                   WHERE i.title_id = b.title_id AND i.number = b.number
                     AND t.id = i.title_id AND i.company_id IS NULL
                   RETURNING 1
                 ), last AS (
                   SELECT title_id, number FROM batch ORDER BY title_id DESC, number DESC LIMIT 1
                 )
                 SELECT (SELECT title_id FROM last), (SELECT number FROM last),
                        (SELECT count(*) FROM updated)",
        )
        .bind(after.0)
        .bind(after.1)
        .bind(batch_size)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        let (Some(title_id), Some(number)) = (last_title, last_number) else {
            break;
        };
        report.batches += 1;
        report.updated += updated.unsigned_abs();
        after = (title_id, number);
        tokio::time::sleep(pause).await;
    }
    report.left_without_company = installments_without_company(pool).await?;
    Ok(report)
}
