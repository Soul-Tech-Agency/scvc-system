use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::application::repositories::traits::settlement_repository::PartnerCreditLine;
use crate::enterprise::entities::offset::FORGOTTEN_REASON;
use crate::enterprise::entities::partner_credit::PartnerCredit;

#[derive(sqlx::FromRow)]
struct LineRow {
    id: Uuid,
    company_id: Uuid,
    partner_id: Uuid,
    settlement_id: Option<Uuid>,
    amount: i64,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    title_id: Uuid,
    title_description: String,
    settled_on: NaiveDate,
    reason: Option<String>,
}

impl From<LineRow> for PartnerCreditLine {
    fn from(row: LineRow) -> Self {
        Self {
            credit: PartnerCredit {
                id: row.id,
                company_id: row.company_id,
                partner_id: row.partner_id,
                settlement_id: row.settlement_id,
                amount: row.amount,
                created_by: row.created_by,
                created_at: row.created_at,
            },
            title_id: row.title_id,
            title_description: row.title_description,
            settled_on: row.settled_on,
            reason: row.reason,
        }
    }
}

pub(super) async fn insert(
    conn: &mut PgConnection,
    credits: &[PartnerCredit],
) -> Result<(), RepositoryError> {
    for credit in credits {
        sqlx::query(
            "INSERT INTO finance.partner_credits
               (id, company_id, partner_id, settlement_id, amount, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(credit.id)
        .bind(credit.company_id)
        .bind(credit.partner_id)
        .bind(credit.settlement_id)
        .bind(credit.amount)
        .bind(credit.created_by)
        .bind(credit.created_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// The partner was forgotten: the reasons of the payments reversed into his credits go with him.
pub(super) async fn forget_reasons(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE finance.settlements s SET reversal_reason = $3
         FROM finance.partner_credits c
         WHERE c.settlement_id = s.id AND c.company_id = s.company_id
           AND c.company_id = $1 AND c.partner_id = $2",
    )
    .bind(company_id)
    .bind(partner_id)
    .bind(FORGOTTEN_REASON)
    .execute(conn)
    .await?;
    Ok(())
}

pub(super) async fn of_partner(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<Vec<PartnerCreditLine>, RepositoryError> {
    Ok(sqlx::query_as::<_, LineRow>(
        "SELECT c.id, c.company_id, c.partner_id, c.settlement_id, c.amount, c.created_by,
                c.created_at, s.title_id, t.description AS title_description, s.settled_on,
                s.reversal_reason AS reason
         FROM finance.partner_credits c
         JOIN finance.settlements s ON s.id = c.settlement_id AND s.company_id = c.company_id
         JOIN finance.titles t ON t.id = s.title_id AND t.company_id = s.company_id
         WHERE c.company_id = $1 AND c.partner_id = $2
         ORDER BY c.created_at, c.id",
    )
    .bind(company_id)
    .bind(partner_id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(PartnerCreditLine::from)
    .collect())
}
