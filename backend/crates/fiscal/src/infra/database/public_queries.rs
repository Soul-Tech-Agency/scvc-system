use chrono::NaiveDate;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::note_maintenance::PgNoteMaintenance;
use crate::application::repositories::traits::note_maintenance::{NoteMaintenance, NoteSnapshot};

pub type FiscalNoteRef = NoteSnapshot;

pub async fn find_fiscal_notes_by_access_key(
    pool: &PgPool,
    company_id: Uuid,
    keys: &[String],
) -> Result<Vec<FiscalNoteRef>, UseCaseError> {
    Ok(PgNoteMaintenance::new(pool.clone())
        .by_access_keys(company_id, keys)
        .await?)
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct SaleNote {
    pub sale_id: Uuid,
    pub invoice_id: Uuid,
    pub number: String,
    pub basis: String,
    pub part_contract_id: Option<Uuid>,
    pub status: String,
}

pub async fn find_sale_notes(
    pool: &PgPool,
    company_id: Uuid,
    sale_ids: &[Uuid],
) -> Result<Vec<SaleNote>, UseCaseError> {
    if sale_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as::<_, SaleNote>(
        "SELECT s.sale_id, i.id AS invoice_id, i.number, s.basis, s.part_contract_id, s.status
         FROM fiscal.issued_invoices s
         JOIN fiscal.invoices i ON i.id = s.invoice_id
         WHERE i.company_id = $1 AND s.sale_id = ANY($2)
           AND s.status IN ('processing', 'authorized')
         ORDER BY s.sale_id, i.created_at, i.id",
    )
    .bind(company_id)
    .bind(sale_ids)
    .fetch_all(pool)
    .await
    .map_err(RepositoryError::from)?)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicataRef {
    pub position: i16,
    pub number: Option<String>,
    pub due_on: NaiveDate,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteForTitle {
    pub invoice_id: Uuid,
    pub number: String,
    pub issued_on: NaiveDate,
    pub total: i64,
    pub company_role: Option<String>,
    pub counterpart_document: Option<String>,
    pub signature: Option<String>,
    pub source: Option<String>,
    pub duplicatas: Vec<DuplicataRef>,
    pub operation: Option<(String, Uuid)>,
    pub active: bool,
}

#[derive(sqlx::FromRow)]
struct NoteRow {
    id: Uuid,
    number: String,
    issued_on: NaiveDate,
    total: i64,
    company_role: Option<String>,
    issuer_document: String,
    recipient_document: Option<String>,
    signature: Option<String>,
    source: Option<String>,
    operation: Option<String>,
    operation_id: Option<Uuid>,
    active: bool,
}

pub async fn find_note_for_title(
    pool: &PgPool,
    company_id: Uuid,
    invoice_id: Uuid,
) -> Result<Option<NoteForTitle>, UseCaseError> {
    let row = sqlx::query_as::<_, NoteRow>(
        "SELECT i.id, i.number, i.issued_on, i.total, d.company_role, i.issuer_document,
                i.recipient_document, d.signature, d.source, o.operation, o.operation_id,
                i.deleted_at IS NULL AS active
         FROM fiscal.invoices i
         LEFT JOIN fiscal.received_invoice_details d ON d.invoice_id = i.id
         LEFT JOIN fiscal.invoice_operations o ON o.invoice_id = i.id
         WHERE i.company_id = $1 AND i.id = $2 AND i.direction = 'received'",
    )
    .bind(company_id)
    .bind(invoice_id)
    .fetch_optional(pool)
    .await
    .map_err(RepositoryError::from)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let duplicatas: Vec<(i16, Option<String>, NaiveDate, i64)> = sqlx::query_as(
        "SELECT position, number, due_on, amount FROM fiscal.invoice_duplicatas
         WHERE invoice_id = $1 AND company_id = $2 ORDER BY position",
    )
    .bind(invoice_id)
    .bind(company_id)
    .fetch_all(pool)
    .await
    .map_err(RepositoryError::from)?;
    let counterpart_document = match row.company_role.as_deref() {
        Some("issuer") => row.recipient_document,
        _ => Some(row.issuer_document),
    };
    Ok(Some(NoteForTitle {
        invoice_id: row.id,
        number: row.number,
        issued_on: row.issued_on,
        total: row.total,
        company_role: row.company_role,
        counterpart_document,
        signature: row.signature,
        source: row.source,
        duplicatas: duplicatas
            .into_iter()
            .map(|(position, number, due_on, amount)| DuplicataRef {
                position,
                number,
                due_on,
                amount,
            })
            .collect(),
        operation: row.operation.zip(row.operation_id),
        active: row.active,
    }))
}
