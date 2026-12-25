use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, write_error};
use crate::application::repositories::traits::paid_by_other_repository::{
    LABEL_GONE, LabelUse, OffsetLabel, PaidByOtherChanges, PaidByOtherRepository,
    ReimbursementChange,
};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::person_card_label::{PersonCardLabel, PersonCardLabelRecord};
use crate::enterprise::entities::title::Title;

#[derive(sqlx::FromRow)]
struct LabelRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<LabelRow> for PersonCardLabel {
    fn from(row: LabelRow) -> Self {
        Self::restore(PersonCardLabelRecord {
            id: row.id,
            company_id: row.company_id,
            name: row.name,
            version: row.version,
            created_at: row.created_at,
            deleted_at: row.deleted_at,
        })
    }
}

pub struct PgPaidByOtherRepository {
    pool: PgPool,
}

impl PgPaidByOtherRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PaidByOtherRepository for PgPaidByOtherRepository {
    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PersonCardLabel>, RepositoryError> {
        Ok(sqlx::query_as::<_, LabelRow>(
            "SELECT id, company_id, name, version, created_at, deleted_at
             FROM finance.card_labels WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(Into::into))
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<PersonCardLabel>, RepositoryError> {
        let rows: Vec<LabelRow> = sqlx::query_as(
            "SELECT id, company_id, name, version, created_at, deleted_at
             FROM finance.card_labels WHERE company_id = $1 AND deleted_at IS NULL
             ORDER BY name, id LIMIT $2 OFFSET $3",
        )
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.card_labels WHERE company_id = $1 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page {
            items: rows.into_iter().map(Into::into).collect(),
            total,
        })
    }

    async fn labels_of(
        &self,
        company_id: Uuid,
        offset_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, OffsetLabel>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT o.offset_id, l.id, l.name
             FROM finance.offset_card_labels o
             JOIN finance.card_labels l ON l.id = o.label_id AND l.company_id = o.company_id
             WHERE o.company_id = $1 AND o.offset_id = ANY($2)",
        )
        .bind(company_id)
        .bind(offset_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(offset_id, id, name)| (offset_id, OffsetLabel { id, name }))
            .collect())
    }
}

/// The cards' step of the lock order (ADR 0053 D4): the labels written, then those used.
pub(super) async fn write_labels(
    conn: &mut PgConnection,
    changes: &PaidByOtherChanges,
) -> Result<(), RepositoryError> {
    for change in &changes.labels {
        match change {
            Stored::New(label) => {
                sqlx::query(
                    "INSERT INTO finance.card_labels
                       (id, company_id, name, version, created_at, deleted_at)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(label.id())
                .bind(label.company_id())
                .bind(label.name())
                .bind(label.version())
                .bind(label.created_at())
                .bind(label.deleted_at())
                .execute(&mut *conn)
                .await?;
            }
            Stored::Changed(label) => {
                let updated = sqlx::query(
                    "UPDATE finance.card_labels
                     SET name = $4, deleted_at = $5, version = version + 1
                     WHERE id = $1 AND company_id = $2 AND version = $3",
                )
                .bind(label.id())
                .bind(label.company_id())
                .bind(label.version())
                .bind(label.name())
                .bind(label.deleted_at())
                .execute(&mut *conn)
                .await?;
                if updated.rows_affected() != 1 {
                    return Err(conflict("card_labels"));
                }
            }
        }
    }
    for used in &changes.used {
        let live: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM finance.card_labels
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL FOR SHARE",
        )
        .bind(used.label_id)
        .bind(used.company_id)
        .fetch_optional(&mut *conn)
        .await?;
        if live.is_none() {
            return Err(RepositoryError::Conflict(LABEL_GONE.to_string()));
        }
    }
    Ok(())
}

pub(super) async fn write_uses(
    conn: &mut PgConnection,
    uses: &[LabelUse],
) -> Result<(), RepositoryError> {
    for used in uses {
        sqlx::query(
            "INSERT INTO finance.offset_card_labels (offset_id, company_id, label_id)
             VALUES ($1, $2, $3)",
        )
        .bind(used.offset_id)
        .bind(used.company_id)
        .bind(used.label_id)
        .execute(&mut *conn)
        .await
        .map_err(write_error)?;
    }
    Ok(())
}

pub(super) async fn write_reimbursements(
    conn: &mut PgConnection,
    changes: &[ReimbursementChange],
) -> Result<(), RepositoryError> {
    for change in changes {
        match change {
            ReimbursementChange::Marked {
                company_id,
                title_id,
                installment_number,
                reimbursement,
            } => {
                sqlx::query(
                    "INSERT INTO finance.title_reimbursements
                       (id, company_id, title_id, installment_number, partner_id, paid_on,
                        created_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(reimbursement.id)
                .bind(company_id)
                .bind(title_id)
                .bind(installment_number)
                .bind(reimbursement.partner_id)
                .bind(reimbursement.paid_on)
                .bind(reimbursement.created_at)
                .execute(&mut *conn)
                .await
                .map_err(write_error)?;
            }
            ReimbursementChange::Undone { company_id, id } => {
                let undone = sqlx::query(
                    "UPDATE finance.title_reimbursements SET undone_at = now()
                     WHERE id = $1 AND company_id = $2 AND undone_at IS NULL",
                )
                .bind(id)
                .bind(company_id)
                .execute(&mut *conn)
                .await?;
                if undone.rows_affected() != 1 {
                    return Err(conflict("title_reimbursements"));
                }
            }
        }
    }
    Ok(())
}

/// Called with the title locked: the undone marks go with it, a live one keeps it.
pub(super) async fn purge_reimbursements(
    conn: &mut PgConnection,
    title: &Title,
) -> Result<(), RepositoryError> {
    let live: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM finance.title_reimbursements
           WHERE title_id = $1 AND company_id = $2 AND undone_at IS NULL)",
    )
    .bind(title.id())
    .bind(title.company_id())
    .fetch_one(&mut *conn)
    .await?;
    if live {
        return Err(conflict("title_reimbursements"));
    }
    sqlx::query("DELETE FROM finance.title_reimbursements WHERE title_id = $1 AND company_id = $2")
        .bind(title.id())
        .bind(title.company_id())
        .execute(&mut *conn)
        .await?;
    Ok(())
}
