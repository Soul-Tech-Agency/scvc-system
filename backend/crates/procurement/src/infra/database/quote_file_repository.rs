use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::OriginalName;
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::quote_file_repository::{
    Added, QuoteFileRepository, Removal,
};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote_file::{MAX_FILES, QuoteFile};
use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

#[derive(sqlx::FromRow)]
pub(super) struct QuoteFileRow {
    id: Uuid,
    company_id: Uuid,
    quote_id: Uuid,
    kind: String,
    content_type: String,
    size_bytes: i64,
    sha256: String,
    original_name: Option<String>,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
}

impl QuoteFileRow {
    pub(super) fn into_file(self) -> Result<QuoteFile, RepositoryError> {
        Ok(QuoteFile {
            id: self.id,
            company_id: self.company_id,
            quote_id: self.quote_id,
            kind: self.kind.parse().map_err(corrupt)?,
            content_type: self.content_type,
            size_bytes: self.size_bytes,
            sha256: self.sha256,
            original_name: self.original_name.as_deref().and_then(OriginalName::new),
            uploaded_by: self.uploaded_by,
            uploaded_at: self.uploaded_at,
        })
    }
}

fn moved() -> RepositoryError {
    RepositoryError::Conflict("procurement.purchase_requests".to_string())
}

async fn kept(
    conn: &mut PgConnection,
    company_id: Uuid,
    quote_id: Uuid,
) -> Result<Vec<QuoteFile>, RepositoryError> {
    let rows: Vec<QuoteFileRow> = sqlx::query_as(
        "SELECT id, company_id, quote_id, kind, content_type, size_bytes, sha256, original_name,
                uploaded_by, uploaded_at
         FROM procurement.quote_files
         WHERE company_id = $1 AND quote_id = $2 AND removed_at IS NULL
         ORDER BY uploaded_at, id",
    )
    .bind(company_id)
    .bind(quote_id)
    .fetch_all(conn)
    .await?;
    rows.into_iter().map(QuoteFileRow::into_file).collect()
}

/// The request's status under the lock of its row, or `None` when the quote is no longer its.
async fn lock_request(
    conn: &mut PgConnection,
    company_id: Uuid,
    request_id: Uuid,
    quote_id: Uuid,
) -> Result<Option<PurchaseRequestStatus>, RepositoryError> {
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM procurement.purchase_requests
         WHERE company_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(request_id)
    .fetch_optional(&mut *conn)
    .await?;
    let has_quote: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM procurement.quotes WHERE request_id = $1 AND id = $2)",
    )
    .bind(request_id)
    .bind(quote_id)
    .fetch_one(conn)
    .await?;
    status
        .filter(|_| has_quote)
        .map(|status| status.parse().map_err(corrupt))
        .transpose()
}

/// Deletes the rows of the quote's files, the removed ones too, and answers the ones still stored.
/// The caller holds the lock of the request's row.
pub(super) async fn delete_of_quote(
    conn: &mut PgConnection,
    company_id: Uuid,
    quote_id: Uuid,
) -> Result<Vec<QuoteFile>, RepositoryError> {
    let files = kept(conn, company_id, quote_id).await?;
    sqlx::query("DELETE FROM procurement.quote_files WHERE company_id = $1 AND quote_id = $2")
        .bind(company_id)
        .bind(quote_id)
        .execute(conn)
        .await?;
    Ok(files)
}

pub struct PgQuoteFileRepository {
    pool: PgPool,
}

impl PgQuoteFileRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl QuoteFileRepository for PgQuoteFileRepository {
    async fn of_quote(
        &self,
        company_id: Uuid,
        quote_id: Uuid,
    ) -> Result<Vec<QuoteFile>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        kept(&mut conn, company_id, quote_id).await
    }

    async fn is_saved(&self, request_id: Uuid, file: &QuoteFile) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        lock_request(&mut tx, file.company_id, request_id, file.quote_id).await?;
        let saved: bool = sqlx::query_scalar(
            "SELECT EXISTS
               (SELECT 1 FROM procurement.quote_files WHERE company_id = $1 AND id = $2)",
        )
        .bind(file.company_id)
        .bind(file.id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(saved)
    }

    async fn add(
        &self,
        request_id: Uuid,
        file: &QuoteFile,
        action: ActionPerformed,
    ) -> Result<Added, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        match lock_request(&mut tx, file.company_id, request_id, file.quote_id).await? {
            None | Some(PurchaseRequestStatus::Canceled) => return Err(moved()),
            Some(_) => {}
        }
        let files = kept(&mut tx, file.company_id, file.quote_id).await?;
        let taken = files.len();
        if let Some(same) = files.into_iter().find(|kept| kept.sha256 == file.sha256) {
            return Ok(Added::Same(same));
        }
        if taken >= MAX_FILES {
            return Ok(Added::Full);
        }
        sqlx::query(
            "INSERT INTO procurement.quote_files
               (id, company_id, quote_id, kind, content_type, size_bytes, sha256, original_name,
                uploaded_by, uploaded_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(file.id)
        .bind(file.company_id)
        .bind(file.quote_id)
        .bind(file.kind.as_str())
        .bind(&file.content_type)
        .bind(file.size_bytes)
        .bind(&file.sha256)
        .bind(file.original_name.as_ref().map(OriginalName::as_str))
        .bind(file.uploaded_by)
        .bind(file.uploaded_at)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(Added::Saved)
    }

    async fn mark_removed(
        &self,
        request: &PurchaseRequest,
        file: &QuoteFile,
        removal: Removal,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let status = lock_request(&mut tx, file.company_id, request.id(), file.quote_id).await?;
        if status != Some(request.status()) {
            return Err(moved());
        }
        let updated = sqlx::query(
            "UPDATE procurement.quote_files
             SET original_name = NULL, removed_by = $4, removed_at = $5
             WHERE company_id = $1 AND quote_id = $2 AND id = $3 AND removed_at IS NULL",
        )
        .bind(file.company_id)
        .bind(file.quote_id)
        .bind(file.id)
        .bind(removal.removed_by)
        .bind(removal.removed_at)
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
