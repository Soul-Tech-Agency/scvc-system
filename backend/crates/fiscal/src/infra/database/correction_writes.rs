use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::enterprise::entities::correction::{CorrectionProtocol, InvoiceCorrection};
use crate::enterprise::value_objects::correction_status::CorrectionStatus;

const TABLE: &str = "fiscal.invoice_corrections";

#[derive(sqlx::FromRow)]
struct CorrectionRow {
    id: Uuid,
    invoice_id: Uuid,
    company_id: Uuid,
    sequence: i16,
    text: String,
    status: String,
    sent_by: Option<Uuid>,
    sent_at: DateTime<Utc>,
    failed_queries: i32,
    queried_at: Option<DateTime<Utc>>,
    code: Option<String>,
    message: Option<String>,
    protocol: Option<String>,
    registered_at: Option<DateTime<Utc>>,
}

impl CorrectionRow {
    fn into_correction(self) -> Result<InvoiceCorrection, RepositoryError> {
        Ok(InvoiceCorrection {
            id: self.id,
            invoice_id: self.invoice_id,
            company_id: self.company_id,
            sequence: self.sequence,
            text: self.text,
            status: self.status.parse::<CorrectionStatus>().map_err(corrupt)?,
            sent_by: self.sent_by,
            sent_at: self.sent_at,
            failed_queries: self.failed_queries,
            queried_at: self.queried_at,
            code: self.code,
            message: self.message,
            protocol: self
                .protocol
                .zip(self.registered_at)
                .map(|(number, registered_at)| CorrectionProtocol {
                    number,
                    registered_at,
                }),
        })
    }
}

pub async fn of_note(
    pool: &PgPool,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Vec<InvoiceCorrection>, RepositoryError> {
    sqlx::query_as::<_, CorrectionRow>(
        "SELECT id, invoice_id, company_id, sequence, text, status, sent_by, sent_at, failed_queries,
                queried_at, code, message, protocol, registered_at
         FROM fiscal.invoice_corrections
         WHERE company_id = $1 AND invoice_id = $2
         ORDER BY sequence DESC, sent_at DESC",
    )
    .bind(company_id)
    .bind(invoice_id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(CorrectionRow::into_correction)
    .collect()
}

pub async fn sending(
    pool: &PgPool,
    company_id: Uuid,
    sent_before: DateTime<Utc>,
) -> Result<Vec<InvoiceCorrection>, RepositoryError> {
    sqlx::query_as::<_, CorrectionRow>(
        "SELECT id, invoice_id, company_id, sequence, text, status, sent_by, sent_at, failed_queries,
                queried_at, code, message, protocol, registered_at
         FROM fiscal.invoice_corrections
         WHERE company_id = $1 AND status = 'sending' AND sent_at < $2
         ORDER BY sent_at, invoice_id",
    )
    .bind(company_id)
    .bind(sent_before)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(CorrectionRow::into_correction)
    .collect()
}

pub async fn event_xml(
    pool: &PgPool,
    company_id: Uuid,
    invoice_id: Uuid,
    sequence: i16,
) -> Result<Option<Vec<u8>>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT event_xml FROM fiscal.invoice_corrections
         WHERE company_id = $1 AND invoice_id = $2 AND sequence = $3
           AND event_xml IS NOT NULL",
    )
    .bind(company_id)
    .bind(invoice_id)
    .bind(sequence)
    .fetch_optional(pool)
    .await?)
}

pub async fn register(
    pool: &PgPool,
    correction: &InvoiceCorrection,
    action: &ActionPerformed,
) -> Result<(), RepositoryError> {
    let mut tx = pool.begin().await?;
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM fiscal.invoices
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(correction.invoice_id)
    .bind(correction.company_id)
    .fetch_optional(&mut *tx)
    .await?;
    let correctable: Option<bool> = sqlx::query_scalar(
        "SELECT status = 'authorized'
                AND (unanswered_cancel_sent_at IS NULL OR unanswered_cancel_reason IS NULL)
         FROM fiscal.issued_invoices WHERE invoice_id = $1",
    )
    .bind(correction.invoice_id)
    .fetch_optional(&mut *tx)
    .await?;
    if locked.is_none() || correctable != Some(true) {
        return Err(conflict(TABLE));
    }
    sqlx::query(
        "INSERT INTO fiscal.invoice_corrections
           (invoice_id, company_id, sequence, text, status, sent_by, sent_at, id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(correction.invoice_id)
    .bind(correction.company_id)
    .bind(correction.sequence)
    .bind(&correction.text)
    .bind(correction.status.as_str())
    .bind(correction.sent_by)
    .bind(correction.sent_at)
    .bind(correction.id)
    .execute(&mut *tx)
    .await?;
    outbox::enqueue(&mut tx, action, &[]).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn save(
    pool: &PgPool,
    correction: &InvoiceCorrection,
    event_xml: Option<&str>,
    action: Option<&ActionPerformed>,
) -> Result<(), RepositoryError> {
    let mut tx = pool.begin().await?;
    let saved = sqlx::query(
        "UPDATE fiscal.invoice_corrections SET
           status = $3, failed_queries = $4, queried_at = $5, code = $6, message = $7,
           protocol = $8, registered_at = $9, event_xml = $10
         WHERE id = $1 AND company_id = $2 AND status = 'sending'",
    )
    .bind(correction.id)
    .bind(correction.company_id)
    .bind(correction.status.as_str())
    .bind(correction.failed_queries)
    .bind(correction.queried_at)
    .bind(correction.code.as_deref())
    .bind(correction.message.as_deref())
    .bind(
        correction
            .protocol
            .as_ref()
            .map(|protocol| protocol.number.as_str()),
    )
    .bind(
        correction
            .protocol
            .as_ref()
            .map(|protocol| protocol.registered_at),
    )
    .bind(event_xml.map(str::as_bytes))
    .execute(&mut *tx)
    .await?;
    if saved.rows_affected() != 1 {
        return Err(conflict(TABLE));
    }
    if let Some(action) = action {
        outbox::enqueue(&mut tx, action, &[]).await?;
    }
    tx.commit().await?;
    Ok(())
}
