use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::conflict;
use super::figure_rules::open_credits;
use crate::application::repositories::traits::settlement_repository::{
    CreditMoveLine, PartnerCreditLine,
};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::offset::FORGOTTEN_REASON;
use crate::enterprise::entities::partner_credit::{
    CreditMoveTarget, CreditMoveUndone, PartnerCredit, PartnerCreditMove,
};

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
            moves: Vec::new(),
        }
    }
}

#[derive(sqlx::FromRow)]
struct MoveRow {
    id: Uuid,
    company_id: Uuid,
    partner_credit_id: Uuid,
    offset_id: Option<Uuid>,
    transaction_id: Option<Uuid>,
    document_ids: Vec<Uuid>,
    amount: i64,
    moved_on: NaiveDate,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversed_by: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
    title_id: Option<Uuid>,
    title_description: Option<String>,
}

impl MoveRow {
    fn into_line(self) -> Result<CreditMoveLine, RepositoryError> {
        let target = match (self.offset_id, self.transaction_id) {
            (Some(offset_id), None) => CreditMoveTarget::Use { offset_id },
            (None, Some(transaction_id)) => CreditMoveTarget::Return {
                transaction_id,
                document_ids: self.document_ids,
            },
            _ => {
                return Err(RepositoryError::Unexpected(
                    "a customer credit's move has no single target".into(),
                ));
            }
        };
        Ok(CreditMoveLine {
            entry: PartnerCreditMove {
                id: self.id,
                company_id: self.company_id,
                credit_id: self.partner_credit_id,
                target,
                amount: self.amount,
                moved_on: self.moved_on,
                created_by: self.created_by,
                created_at: self.created_at,
                undone: self
                    .reversed_by
                    .zip(self.reversed_at)
                    .map(|(by, at)| CreditMoveUndone {
                        by,
                        at,
                        reason: self.reversal_reason,
                    }),
            },
            title: self.title_id.zip(self.title_description),
        })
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

/// Under the credit's lock, read again after it: a use and a return at the same time never take
/// more than its amount, and one proof never serves two returns.
pub(super) async fn write_moves(
    conn: &mut PgConnection,
    changes: &[Stored<PartnerCreditMove>],
) -> Result<(), RepositoryError> {
    for change in changes {
        let entry = change.entity();
        let amount: Option<i64> = sqlx::query_scalar(
            "SELECT amount FROM finance.partner_credits
             WHERE id = $1 AND company_id = $2 FOR UPDATE",
        )
        .bind(entry.credit_id)
        .bind(entry.company_id)
        .fetch_optional(&mut *conn)
        .await?;
        let amount = amount.ok_or_else(|| conflict("partner_credits"))?;
        match change {
            Stored::New(entry) => {
                let (taken, proof_used): (i64, bool) = sqlx::query_as(
                    "SELECT COALESCE(SUM(amount), 0)::bigint,
                            COALESCE(bool_or(document_ids && $3), false)
                     FROM finance.partner_credit_moves
                     WHERE company_id = $1 AND partner_credit_id = $2 AND reversed_at IS NULL",
                )
                .bind(entry.company_id)
                .bind(entry.credit_id)
                .bind(entry.document_ids())
                .fetch_one(&mut *conn)
                .await?;
                if proof_used || taken + entry.amount > amount {
                    return Err(conflict("partner_credits"));
                }
                let (offset_id, transaction_id) = match entry.target {
                    CreditMoveTarget::Use { offset_id } => (Some(offset_id), None),
                    CreditMoveTarget::Return { transaction_id, .. } => (None, Some(transaction_id)),
                };
                sqlx::query(
                    "INSERT INTO finance.partner_credit_moves
                       (id, company_id, partner_credit_id, offset_id, transaction_id,
                        document_ids, amount, moved_on, created_by, created_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                )
                .bind(entry.id)
                .bind(entry.company_id)
                .bind(entry.credit_id)
                .bind(offset_id)
                .bind(transaction_id)
                .bind(entry.document_ids())
                .bind(entry.amount)
                .bind(entry.moved_on)
                .bind(entry.created_by)
                .bind(entry.created_at)
                .execute(&mut *conn)
                .await?;
            }
            Stored::Changed(entry) => {
                let undone = entry
                    .undone
                    .as_ref()
                    .ok_or_else(|| conflict("partner_credits"))?;
                let updated = sqlx::query(
                    "UPDATE finance.partner_credit_moves
                     SET reversed_by = $3, reversed_at = $4, reversal_reason = $5
                     WHERE id = $1 AND company_id = $2 AND reversed_at IS NULL",
                )
                .bind(entry.id)
                .bind(entry.company_id)
                .bind(undone.by)
                .bind(undone.at)
                .bind(&undone.reason)
                .execute(&mut *conn)
                .await?;
                if updated.rows_affected() == 0 {
                    return Err(conflict("partner_credits"));
                }
            }
        }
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

/// The credits of a partner, or the one asked, each with what was done with it.
pub(super) async fn find(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Option<Uuid>,
    id: Option<Uuid>,
) -> Result<Vec<PartnerCreditLine>, RepositoryError> {
    let mut lines: Vec<PartnerCreditLine> = sqlx::query_as::<_, LineRow>(
        "SELECT c.id, c.company_id, c.partner_id, c.settlement_id, c.amount, c.created_by,
                c.created_at, s.title_id, t.description AS title_description, s.settled_on,
                s.reversal_reason AS reason
         FROM finance.partner_credits c
         JOIN finance.settlements s ON s.id = c.settlement_id AND s.company_id = c.company_id
         JOIN finance.titles t ON t.id = s.title_id AND t.company_id = s.company_id
         WHERE c.company_id = $1 AND ($2::uuid IS NULL OR c.partner_id = $2)
           AND ($3::uuid IS NULL OR c.id = $3)
         ORDER BY c.created_at, c.id",
    )
    .bind(company_id)
    .bind(partner_id)
    .bind(id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(PartnerCreditLine::from)
    .collect();
    if lines.is_empty() {
        return Ok(lines);
    }
    let ids: Vec<Uuid> = lines.iter().map(|line| line.credit.id).collect();
    let moves = sqlx::query_as::<_, MoveRow>(
        "SELECT m.id, m.company_id, m.partner_credit_id, m.offset_id, m.transaction_id,
                m.document_ids, m.amount, m.moved_on, m.created_by, m.created_at, m.reversed_by,
                m.reversed_at, m.reversal_reason, t.id AS title_id,
                t.description AS title_description
         FROM finance.partner_credit_moves m
         LEFT JOIN LATERAL (
           SELECT s.title_id FROM finance.settlements s
           WHERE s.offset_id = m.offset_id AND s.company_id = m.company_id LIMIT 1) s ON true
         LEFT JOIN finance.titles t ON t.id = s.title_id AND t.company_id = m.company_id
         WHERE m.company_id = $1 AND m.partner_credit_id = ANY($2)
         ORDER BY m.created_at, m.id",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    for row in moves {
        let used = row.into_line()?;
        if let Some(line) = lines
            .iter_mut()
            .find(|line| line.credit.id == used.entry.credit_id)
        {
            line.moves.push(used);
        }
    }
    Ok(lines)
}
