use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::partner_contract_attachment_repository::{
    PartnerAttachmentAdded, PartnerContractAttachmentRepository,
};
use crate::enterprise::entities::contract_attachment::{
    ContractAttachment, ContractAttachmentRecord, LIMIT, Removal,
};
use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;

macro_rules! attachment_select {
    () => {
        "SELECT id, company_id, partner_contract_id, withdrawal_id, kind, content_type,
                size_bytes, sha256, uploaded_by, uploaded_at, removed_by, removed_at
         FROM finance.partner_contract_attachments "
    };
}

#[derive(sqlx::FromRow)]
struct AttachmentRow {
    id: Uuid,
    company_id: Uuid,
    partner_contract_id: Uuid,
    withdrawal_id: Option<Uuid>,
    kind: String,
    content_type: String,
    size_bytes: i64,
    sha256: String,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
}

impl AttachmentRow {
    fn into_attachment(self) -> Result<PartnerContractAttachment, RepositoryError> {
        let file = ContractAttachment::restore(ContractAttachmentRecord {
            id: self.id,
            company_id: self.company_id,
            contract_id: self.partner_contract_id,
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
            original_name: None,
        })
        .map_err(corrupt)?;
        Ok(PartnerContractAttachment::new(file, self.withdrawal_id))
    }
}

/// Marks it removed inside the caller's transaction (the contract's removal uses it too).
pub async fn mark_removed(
    conn: &mut PgConnection,
    attachment: &PartnerContractAttachment,
) -> Result<bool, RepositoryError> {
    let Some(removal) = attachment.removal() else {
        return Ok(false);
    };
    let updated = sqlx::query(
        "UPDATE finance.partner_contract_attachments SET removed_by = $3, removed_at = $4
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
    partner_contract_id: Uuid,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM finance.partner_contract_attachments
         WHERE company_id = $1 AND partner_contract_id = $2 AND removed_at IS NULL",
    )
    .bind(company_id)
    .bind(partner_contract_id)
    .fetch_one(&mut *conn)
    .await?)
}

pub struct PgPartnerContractAttachmentRepository {
    pool: PgPool,
}

impl PgPartnerContractAttachmentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PartnerContractAttachmentRepository for PgPartnerContractAttachmentRepository {
    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<PartnerContractAttachment>, RepositoryError> {
        if contract_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<AttachmentRow> = sqlx::query_as(concat!(
            attachment_select!(),
            "WHERE company_id = $1 AND partner_contract_id = ANY($2) ORDER BY uploaded_at, id"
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
            "SELECT id FROM finance.partner_contracts
             WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(company_id)
        .bind(contract_id)
        .execute(&mut *tx)
        .await?;
        let saved: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.partner_contract_attachments
             WHERE company_id = $1 AND partner_contract_id = $2 AND id = $3)",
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
        attachment: &PartnerContractAttachment,
        action: ActionPerformed,
    ) -> Result<PartnerAttachmentAdded, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let live: Option<bool> = sqlx::query_scalar(
            "SELECT removed_at IS NULL FROM finance.partner_contracts
             WHERE company_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(attachment.company_id())
        .bind(attachment.partner_contract_id())
        .fetch_optional(&mut *tx)
        .await?;
        if live != Some(true) {
            return Ok(PartnerAttachmentAdded::ContractGone);
        }
        let same: Option<AttachmentRow> = sqlx::query_as(concat!(
            attachment_select!(),
            "WHERE company_id = $1 AND partner_contract_id = $2 AND sha256 = $3
               AND removed_at IS NULL"
        ))
        .bind(attachment.company_id())
        .bind(attachment.partner_contract_id())
        .bind(attachment.file().sha256())
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(same) = same {
            return Ok(PartnerAttachmentAdded::Existing(same.into_attachment()?));
        }
        let kept = kept_of(
            &mut tx,
            attachment.company_id(),
            attachment.partner_contract_id(),
        )
        .await?;
        if usize::try_from(kept).unwrap_or(usize::MAX) >= LIMIT {
            return Ok(PartnerAttachmentAdded::LimitReached);
        }
        let file = attachment.file();
        sqlx::query(
            "INSERT INTO finance.partner_contract_attachments
               (id, company_id, partner_contract_id, withdrawal_id, kind, content_type,
                size_bytes, sha256, uploaded_by, uploaded_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(attachment.id())
        .bind(attachment.company_id())
        .bind(attachment.partner_contract_id())
        .bind(attachment.withdrawal_id())
        .bind(file.kind().as_str())
        .bind(file.content_type())
        .bind(file.size_bytes())
        .bind(file.sha256())
        .bind(file.uploaded_by())
        .bind(file.uploaded_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(PartnerAttachmentAdded::Added)
    }

    async fn mark_removed(
        &self,
        attachment: &PartnerContractAttachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !mark_removed(&mut tx, attachment).await? {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn name_the_load(
        &self,
        attachment: &PartnerContractAttachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE finance.partner_contract_attachments SET withdrawal_id = $3
             WHERE company_id = $1 AND id = $2 AND removed_at IS NULL",
        )
        .bind(attachment.company_id())
        .bind(attachment.id())
        .bind(attachment.withdrawal_id())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}
