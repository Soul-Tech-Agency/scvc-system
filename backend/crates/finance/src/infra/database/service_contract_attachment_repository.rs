use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::contract_attachment_repository::{
    AttachmentAdded, AttachmentRemoved, ContractAttachmentRepository,
};
use crate::enterprise::entities::contract_attachment::{
    ContractAttachment, ContractAttachmentRecord, LIMIT, Removal,
};

macro_rules! attachment_select {
    () => {
        "SELECT id, company_id, service_contract_id AS contract_id, kind, content_type, size_bytes, sha256,
                uploaded_by, uploaded_at, removed_by, removed_at, original_name
         FROM finance.service_contract_attachments "
    };
}

#[derive(sqlx::FromRow)]
struct AttachmentRow {
    id: Uuid,
    company_id: Uuid,
    contract_id: Uuid,
    kind: String,
    content_type: String,
    size_bytes: i64,
    sha256: String,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
    original_name: Option<String>,
}

impl AttachmentRow {
    fn into_attachment(self) -> Result<ContractAttachment, RepositoryError> {
        ContractAttachment::restore(ContractAttachmentRecord {
            id: self.id,
            company_id: self.company_id,
            contract_id: self.contract_id,
            kind: self.kind.parse().map_err(corrupt)?,
            content_type: self.content_type,
            size_bytes: self.size_bytes,
            sha256: self.sha256,
            uploaded_by: self.uploaded_by,
            uploaded_at: self.uploaded_at,
            removal: self
                .removed_by
                .zip(self.removed_at)
                .map(|(removed_by, removed_at)| Removal {
                    removed_by,
                    removed_at,
                }),
            original_name: self.original_name,
        })
        .map_err(corrupt)
    }
}

pub async fn mark_removed(
    conn: &mut PgConnection,
    attachment: &ContractAttachment,
) -> Result<bool, RepositoryError> {
    let Some(removal) = attachment.removal() else {
        return Ok(false);
    };
    let updated = sqlx::query(
        "UPDATE finance.service_contract_attachments
         SET removed_by = $3, removed_at = $4, original_name = NULL
         WHERE company_id = $1 AND id = $2 AND removed_at IS NULL",
    )
    .bind(attachment.company_id())
    .bind(attachment.id())
    .bind(removal.removed_by)
    .bind(removal.removed_at)
    .execute(&mut *conn)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn kept_of(
    conn: &mut PgConnection,
    company_id: Uuid,
    contract_id: Uuid,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM finance.service_contract_attachments
         WHERE company_id = $1 AND service_contract_id = $2 AND removed_at IS NULL",
    )
    .bind(company_id)
    .bind(contract_id)
    .fetch_one(&mut *conn)
    .await?)
}

pub struct PgServiceContractAttachmentRepository {
    pool: PgPool,
}

impl PgServiceContractAttachmentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ContractAttachmentRepository for PgServiceContractAttachmentRepository {
    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractAttachment>, RepositoryError> {
        if contract_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<AttachmentRow> = sqlx::query_as(concat!(
            attachment_select!(),
            "WHERE company_id = $1 AND service_contract_id = ANY($2) ORDER BY uploaded_at, id"
        ))
        .bind(company_id)
        .bind(contract_ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(AttachmentRow::into_attachment)
            .collect()
    }

    async fn is_saved(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "SELECT id FROM finance.service_contracts WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(company_id)
        .bind(contract_id)
        .execute(&mut *tx)
        .await?;
        let saved: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.service_contract_attachments
             WHERE company_id = $1 AND service_contract_id = $2 AND id = $3)",
        )
        .bind(company_id)
        .bind(contract_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(saved)
    }

    async fn add(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
    ) -> Result<AttachmentAdded, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let live: Option<bool> = sqlx::query_scalar(
            "SELECT deleted_at IS NULL FROM finance.service_contracts
             WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(attachment.company_id())
        .bind(attachment.contract_id())
        .fetch_optional(&mut *tx)
        .await?;
        if live != Some(true) {
            return Ok(AttachmentAdded::ContractGone);
        }
        let same: Option<AttachmentRow> = sqlx::query_as(concat!(
            attachment_select!(),
            "WHERE company_id = $1 AND service_contract_id = $2 AND sha256 = $3 AND removed_at IS NULL"
        ))
        .bind(attachment.company_id())
        .bind(attachment.contract_id())
        .bind(attachment.sha256())
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(same) = same {
            return Ok(AttachmentAdded::Existing(same.into_attachment()?));
        }
        let kept = kept_of(&mut tx, attachment.company_id(), attachment.contract_id()).await?;
        if usize::try_from(kept).unwrap_or(usize::MAX) >= LIMIT {
            return Ok(AttachmentAdded::LimitReached);
        }
        sqlx::query(
            "INSERT INTO finance.service_contract_attachments
               (id, company_id, service_contract_id, kind, content_type, size_bytes, sha256,
                uploaded_by, uploaded_at, original_name)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(attachment.id())
        .bind(attachment.company_id())
        .bind(attachment.contract_id())
        .bind(attachment.kind().as_str())
        .bind(attachment.content_type())
        .bind(attachment.size_bytes())
        .bind(attachment.sha256())
        .bind(attachment.uploaded_by())
        .bind(attachment.uploaded_at())
        .bind(attachment.original_name().map(|name| name.as_str()))
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(AttachmentAdded::Added)
    }

    async fn mark_removed(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
        even_closed: bool,
    ) -> Result<AttachmentRemoved, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let closed: Option<bool> = sqlx::query_scalar(
            "SELECT closed_at IS NOT NULL FROM finance.service_contracts
             WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(attachment.company_id())
        .bind(attachment.contract_id())
        .fetch_optional(&mut *tx)
        .await?;
        if closed == Some(true) && !even_closed {
            return Ok(AttachmentRemoved::ContractClosed);
        }
        if closed.is_none() || !mark_removed(&mut tx, attachment).await? {
            return Ok(AttachmentRemoved::Gone);
        }
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(AttachmentRemoved::Removed)
    }
}
