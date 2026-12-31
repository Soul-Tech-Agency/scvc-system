use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::figure_rules::open_credits;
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

/// The partner was forgotten: the reasons of the payments reversed into his credits, and
/// of what was undone in them, go with him.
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
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "WITH undone AS (
           UPDATE finance.partner_credit_moves m SET reversal_reason = $3
           FROM finance.partner_credits c
           WHERE c.id = m.partner_credit_id AND c.company_id = m.company_id
             AND c.company_id = $1 AND c.partner_id = $2 AND m.reversed_at IS NOT NULL
           RETURNING m.offset_id
         ), offsets AS (
           UPDATE finance.offsets o SET reversal_reason = $3
           FROM undone WHERE o.id = undone.offset_id AND o.company_id = $1
         )
         UPDATE finance.settlements s SET reversal_reason = $3
         FROM undone WHERE s.offset_id = undone.offset_id AND s.company_id = $1",
    )
    .bind(company_id)
    .bind(partner_id)
    .bind(FORGOTTEN_REASON)
    .execute(conn)
    .await?;
    Ok(())
}

/// What is left of every credit of the company.
pub(super) async fn open_total(pool: &PgPool, company_id: Uuid) -> Result<i64, RepositoryError> {
    Ok(
        sqlx::query_scalar(concat!("SELECT ", open_credits!(), "::bigint"))
            .bind(company_id)
            .fetch_one(pool)
            .await?,
    )
}

/// Each credit with what is left of it: the next version uses and gives back parts of one.
pub(super) async fn of_partner(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<Vec<PartnerCreditLine>, RepositoryError> {
    Ok(sqlx::query_as::<_, LineRow>(
        "SELECT c.id, c.company_id, c.partner_id, c.settlement_id, rest.amount, c.created_by,
                c.created_at, s.title_id, t.description AS title_description, s.settled_on,
                s.reversal_reason AS reason
         FROM finance.partner_credits c
         JOIN finance.settlements s ON s.id = c.settlement_id AND s.company_id = c.company_id
         JOIN finance.titles t ON t.id = s.title_id AND t.company_id = s.company_id
         CROSS JOIN LATERAL (
           SELECT (c.amount - COALESCE(SUM(m.amount), 0))::bigint AS amount
           FROM finance.partner_credit_moves m
           WHERE m.partner_credit_id = c.id AND m.company_id = c.company_id
             AND m.reversed_at IS NULL) rest
         WHERE c.company_id = $1 AND c.partner_id = $2 AND rest.amount > 0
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
