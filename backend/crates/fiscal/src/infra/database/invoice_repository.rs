use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::Document;
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::import_repository::{keyed_notes, tombstone};
use super::locks;
use super::note_writes::{apply, caller_of, lock_title_link, note_changed};
use super::{conflict, corrupt};
use crate::application::repositories::traits::import_repository::{
    KeyedNote, NoteOutcome, NoteWrite, TitleGuard,
};
use crate::application::repositories::traits::invoice_repository::{
    ACTIVE_SALE_CONFLICT, FileContent, FileInfo, InvoiceFilter, InvoiceRepository, NewFile,
    ReceivedDetails, SaleGuard, StoredFile,
};
use crate::enterprise::entities::invoice::{
    Cancellation, Invoice, InvoiceRecord, IssueData, SefazAnswer,
};
use crate::enterprise::value_objects::access_key::AccessKey;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceDirection, InvoiceKind, InvoiceOperation, IssueStatus, OperationKind,
    SefazStep,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::note_basis::NoteBasis;

const TABLE: &str = "fiscal.invoices";
pub const HAS_TITLE: &str =
    "Esta nota já gerou uma conta. Remova a conta para ligar a nota a outra operação.";

macro_rules! select_invoices {
    () => {
        "SELECT i.id, i.company_id, i.direction, i.kind, i.access_key, i.number, i.series,
                i.issuer_document, i.issuer_name, i.recipient_document, i.issued_on, i.total,
                i.created_at, i.deleted_at, o.operation, o.operation_id, s.status, s.environment,
                s.tax_rule_id, s.processing_since, s.additional_info, s.basis, s.part_contract_id,
                c.reason, c.protocol, c.canceled_at
         FROM fiscal.invoices i
         LEFT JOIN fiscal.invoice_operations o ON o.invoice_id = i.id
         LEFT JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
         LEFT JOIN fiscal.invoice_cancellations c ON c.invoice_id = i.id"
    };
}

macro_rules! filter_invoices {
    () => {
        " WHERE i.company_id = $1 AND i.deleted_at IS NULL
            AND ($2::text IS NULL OR i.direction = $2)
            AND ($3::text IS NULL OR i.kind = $3)
            AND ($4::text IS NULL OR s.status = $4)
            AND ($5::text IS NULL OR o.operation = $5)
            AND ($6::uuid IS NULL OR o.operation_id = $6)
            AND ($7::text IS NULL OR i.issuer_document = $7 OR i.recipient_document = $7)
            AND ($8::date IS NULL OR i.issued_on >= $8)
            AND ($9::date IS NULL OR i.issued_on <= $9)"
    };
}

#[derive(sqlx::FromRow)]
struct InvoiceRow {
    id: Uuid,
    company_id: Uuid,
    direction: String,
    kind: String,
    access_key: Option<String>,
    number: String,
    series: Option<String>,
    issuer_document: String,
    issuer_name: String,
    recipient_document: Option<String>,
    issued_on: NaiveDate,
    total: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    operation: Option<String>,
    operation_id: Option<Uuid>,
    status: Option<String>,
    environment: Option<String>,
    tax_rule_id: Option<Uuid>,
    processing_since: Option<DateTime<Utc>>,
    additional_info: Option<String>,
    basis: Option<String>,
    part_contract_id: Option<Uuid>,
    reason: Option<String>,
    protocol: Option<String>,
    canceled_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct AnswerRow {
    invoice_id: Uuid,
    answered_at: DateTime<Utc>,
    step: String,
    result: String,
    code: String,
    message: String,
    reference: Option<String>,
}

impl AnswerRow {
    fn into_answer(self) -> Result<SefazAnswer, RepositoryError> {
        Ok(SefazAnswer {
            step: self.step.parse::<SefazStep>().map_err(corrupt)?,
            result: self.result.parse::<IssueStatus>().map_err(corrupt)?,
            code: self.code,
            message: self.message,
            reference: self.reference,
            answered_at: self.answered_at,
        })
    }
}

impl InvoiceRow {
    fn into_invoice(self, answers: Vec<SefazAnswer>) -> Result<Invoice, RepositoryError> {
        let operation = match (self.operation, self.operation_id) {
            (Some(kind), Some(id)) => Some(InvoiceOperation::new(
                kind.parse::<OperationKind>().map_err(corrupt)?,
                id,
            )),
            _ => None,
        };
        let cancellation = match (self.reason, self.protocol, self.canceled_at) {
            (Some(reason), Some(protocol), Some(canceled_at)) => {
                Some(Cancellation::new(&reason, &protocol, canceled_at).map_err(corrupt)?)
            }
            _ => None,
        };
        let issue = match (
            self.status,
            self.environment,
            self.tax_rule_id,
            self.processing_since,
            self.basis,
        ) {
            (
                Some(status),
                Some(environment),
                Some(tax_rule_id),
                Some(processing_since),
                Some(basis),
            ) => Some(IssueData {
                status: status.parse::<IssueStatus>().map_err(corrupt)?,
                environment: environment.parse::<NfeEnvironment>().map_err(corrupt)?,
                tax_rule_id,
                processing_since,
                answers,
                cancellation,
                additional_info: self.additional_info,
                basis: NoteBasis::restore(&basis, self.part_contract_id).map_err(corrupt)?,
            }),
            _ => None,
        };
        Invoice::restore(InvoiceRecord {
            id: self.id,
            company_id: self.company_id,
            direction: self
                .direction
                .parse::<InvoiceDirection>()
                .map_err(corrupt)?,
            kind: self.kind.parse::<InvoiceKind>().map_err(corrupt)?,
            access_key: self
                .access_key
                .as_deref()
                .map(AccessKey::new)
                .transpose()
                .map_err(corrupt)?,
            number: self.number,
            series: self.series,
            issuer_document: Document::new(&self.issuer_document).map_err(corrupt)?,
            issuer_name: self.issuer_name,
            recipient_document: self
                .recipient_document
                .as_deref()
                .map(Document::new)
                .transpose()
                .map_err(corrupt)?,
            issued_on: self.issued_on,
            total: self.total,
            operation,
            issue,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(sqlx::FromRow)]
struct DetailsRow {
    invoice_id: Uuid,
    company_role: String,
    source: String,
    signature: String,
    signature_problem: Option<String>,
    signature_kept_by: Option<Uuid>,
    signature_kept_at: Option<DateTime<Utc>>,
    protocol_status: Option<i16>,
    protocol_number: Option<String>,
    duplicatas: String,
    duplicatas_count: i64,
    duplicatas_total: i64,
}

pub struct PgInvoiceRepository {
    pool: PgPool,
}

impl PgInvoiceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn assemble(&self, rows: Vec<InvoiceRow>) -> Result<Vec<Invoice>, RepositoryError> {
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut answers: HashMap<Uuid, Vec<SefazAnswer>> = HashMap::new();
        if !ids.is_empty() {
            let rows = sqlx::query_as::<_, AnswerRow>(
                "SELECT invoice_id, answered_at, step, result, code, message, reference
                 FROM fiscal.sefaz_answers
                 WHERE invoice_id = ANY($1)
                 ORDER BY invoice_id, answered_at",
            )
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?;
            for row in rows {
                let invoice_id = row.invoice_id;
                answers
                    .entry(invoice_id)
                    .or_default()
                    .push(row.into_answer()?);
            }
        }
        rows.into_iter()
            .map(|row| {
                let mine = answers.remove(&row.id).unwrap_or_default();
                row.into_invoice(mine)
            })
            .collect()
    }

    async fn one(
        &self,
        query: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Invoice>, RepositoryError> {
        let rows = sqlx::query_as::<_, InvoiceRow>(query)
            .bind(company_id)
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
        Ok(self.assemble(rows).await?.into_iter().next())
    }
}

async fn insert_invoice(conn: &mut PgConnection, invoice: &Invoice) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO fiscal.invoices
           (id, company_id, direction, kind, access_key, number, series, issuer_document,
            issuer_name, recipient_document, issued_on, total, created_at, deleted_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(invoice.id())
    .bind(invoice.company_id())
    .bind(invoice.direction().as_str())
    .bind(invoice.kind().as_str())
    .bind(invoice.access_key().map(AccessKey::as_str))
    .bind(invoice.number())
    .bind(invoice.series())
    .bind(invoice.issuer_document().as_str())
    .bind(invoice.issuer_name())
    .bind(invoice.recipient_document().map(Document::as_str))
    .bind(invoice.issued_on())
    .bind(invoice.total())
    .bind(invoice.created_at())
    .bind(invoice.deleted_at())
    .execute(&mut *conn)
    .await?;
    write_operation(conn, invoice).await
}

async fn write_operation(
    conn: &mut PgConnection,
    invoice: &Invoice,
) -> Result<(), RepositoryError> {
    match invoice.operation() {
        Some(operation) => {
            sqlx::query(
                "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (invoice_id) DO UPDATE SET
                   operation = EXCLUDED.operation, operation_id = EXCLUDED.operation_id",
            )
            .bind(invoice.id())
            .bind(operation.kind().as_str())
            .bind(operation.id())
            .execute(&mut *conn)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM fiscal.invoice_operations WHERE invoice_id = $1")
                .bind(invoice.id())
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

fn sale_of(invoice: &Invoice) -> Result<Uuid, RepositoryError> {
    match invoice.operation() {
        Some(InvoiceOperation::Sale(sale_id)) => Ok(sale_id),
        _ => Err(RepositoryError::Unexpected(
            "an issued note always belongs to a sale".into(),
        )),
    }
}

async fn claim_sale(
    conn: &mut PgConnection,
    invoice: &Invoice,
    guard: &dyn SaleGuard,
) -> Result<(), UseCaseError> {
    let sale_id = sale_of(invoice)?;
    let basis = invoice
        .basis()
        .ok_or_else(|| RepositoryError::Unexpected("an issued note always has its basis".into()))?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(locks::sale_notes(invoice.company_id(), sale_id))
        .execute(&mut *conn)
        .await
        .map_err(RepositoryError::from)?;
    let live: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT s.basis, s.part_contract_id
         FROM fiscal.issued_invoices s
         JOIN fiscal.invoices i ON i.id = s.invoice_id
         WHERE i.company_id = $1 AND s.sale_id = $2 AND s.invoice_id <> $3
           AND s.status IN ('processing', 'authorized')",
    )
    .bind(invoice.company_id())
    .bind(sale_id)
    .bind(invoice.id())
    .fetch_all(&mut *conn)
    .await
    .map_err(RepositoryError::from)?;
    let live = live
        .into_iter()
        .map(|(basis, part)| NoteBasis::restore(&basis, part))
        .collect::<Result<Vec<_>, _>>()
        .map_err(corrupt)?;
    match basis.claim(&live) {
        Err(error) if NoteBasis::is_already_invoiced(&error) => {
            return Err(conflict(ACTIVE_SALE_CONFLICT).into());
        }
        other => other?,
    }
    guard.unchanged().await
}

async fn register_in(
    conn: &mut PgConnection,
    invoice: &Invoice,
    number: i64,
    action: &ActionPerformed,
) -> Result<(), RepositoryError> {
    let taken = sqlx::query(
        "UPDATE fiscal.profiles SET next_number = next_number + 1
         WHERE company_id = $1 AND next_number = $2",
    )
    .bind(invoice.company_id())
    .bind(number)
    .execute(&mut *conn)
    .await?;
    if taken.rows_affected() != 1 {
        return Err(conflict("fiscal.profiles.next_number"));
    }
    let invoiced: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM fiscal.issued_invoices s
           JOIN fiscal.invoices i ON i.id = s.invoice_id
           WHERE i.company_id = $1 AND s.sale_id = $2
             AND s.status IN ('processing', 'authorized'))",
    )
    .bind(invoice.company_id())
    .bind(sale_of(invoice)?)
    .fetch_one(&mut *conn)
    .await?;
    if invoiced {
        return Err(conflict(ACTIVE_SALE_CONFLICT));
    }
    insert_invoice(conn, invoice).await?;
    write_issue(conn, invoice).await?;
    let event = note_changed(
        conn,
        &caller_of(action),
        invoice.company_id(),
        invoice.id(),
        false,
        false,
    )
    .await?;
    outbox::enqueue(conn, action, &[event]).await?;
    Ok(())
}

async fn save_in(
    conn: &mut PgConnection,
    invoice: &Invoice,
    previous: Option<IssueStatus>,
    files: &[NewFile],
    action: &ActionPerformed,
) -> Result<(), RepositoryError> {
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM fiscal.invoices
         WHERE id = $1 AND company_id = $2
         FOR UPDATE",
    )
    .bind(invoice.id())
    .bind(invoice.company_id())
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Err(conflict(TABLE));
    }
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT status FROM fiscal.issued_invoices
         WHERE invoice_id = $1
         FOR UPDATE",
    )
    .bind(invoice.id())
    .fetch_optional(&mut *conn)
    .await?;
    if stored.as_deref() != previous.map(|status| status.as_str()) {
        return Err(conflict(TABLE));
    }
    sqlx::query(
        "UPDATE fiscal.invoices SET
           kind = $3, access_key = $4, number = $5, series = $6, issuer_document = $7,
           issuer_name = $8, recipient_document = $9, issued_on = $10, total = $11,
           deleted_at = $12
         WHERE id = $1 AND company_id = $2",
    )
    .bind(invoice.id())
    .bind(invoice.company_id())
    .bind(invoice.kind().as_str())
    .bind(invoice.access_key().map(AccessKey::as_str))
    .bind(invoice.number())
    .bind(invoice.series())
    .bind(invoice.issuer_document().as_str())
    .bind(invoice.issuer_name())
    .bind(invoice.recipient_document().map(Document::as_str))
    .bind(invoice.issued_on())
    .bind(invoice.total())
    .bind(invoice.deleted_at())
    .execute(&mut *conn)
    .await?;
    write_operation(conn, invoice).await?;
    write_issue(conn, invoice).await?;
    write_files(conn, invoice.id(), files).await?;
    let event = note_changed(
        conn,
        &caller_of(action),
        invoice.company_id(),
        invoice.id(),
        false,
        false,
    )
    .await?;
    outbox::enqueue(conn, action, &[event]).await?;
    Ok(())
}

async fn write_issue(conn: &mut PgConnection, invoice: &Invoice) -> Result<(), RepositoryError> {
    let Some(issue) = invoice.issue() else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO fiscal.issued_invoices
           (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
            additional_info, basis, part_contract_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (invoice_id) DO UPDATE SET
           status = EXCLUDED.status, environment = EXCLUDED.environment,
           tax_rule_id = EXCLUDED.tax_rule_id, processing_since = EXCLUDED.processing_since,
           additional_info = EXCLUDED.additional_info",
    )
    .bind(invoice.id())
    .bind(sale_of(invoice)?)
    .bind(issue.status.as_str())
    .bind(issue.environment.as_str())
    .bind(issue.tax_rule_id)
    .bind(issue.processing_since)
    .bind(issue.additional_info.as_deref())
    .bind(issue.basis.as_str())
    .bind(issue.basis.part_contract_id())
    .execute(&mut *conn)
    .await?;
    if !issue.answers.is_empty() {
        let answered_at: Vec<DateTime<Utc>> = issue
            .answers
            .iter()
            .map(|answer| answer.answered_at)
            .collect();
        let steps: Vec<&str> = issue
            .answers
            .iter()
            .map(|answer| answer.step.as_str())
            .collect();
        let results: Vec<&str> = issue
            .answers
            .iter()
            .map(|answer| answer.result.as_str())
            .collect();
        let codes: Vec<&str> = issue
            .answers
            .iter()
            .map(|answer| answer.code.as_str())
            .collect();
        let messages: Vec<&str> = issue
            .answers
            .iter()
            .map(|answer| answer.message.as_str())
            .collect();
        let references: Vec<Option<&str>> = issue
            .answers
            .iter()
            .map(|answer| answer.reference.as_deref())
            .collect();
        sqlx::query(
            "INSERT INTO fiscal.sefaz_answers
               (invoice_id, answered_at, step, result, code, message, reference)
             SELECT $1, * FROM UNNEST($2::timestamptz[], $3::text[], $4::text[], $5::text[],
                                      $6::text[], $7::text[])
             ON CONFLICT (invoice_id, answered_at) DO NOTHING",
        )
        .bind(invoice.id())
        .bind(&answered_at)
        .bind(&steps)
        .bind(&results)
        .bind(&codes)
        .bind(&messages)
        .bind(&references)
        .execute(&mut *conn)
        .await?;
    }
    if let Some(cancellation) = &issue.cancellation {
        sqlx::query(
            "INSERT INTO fiscal.invoice_cancellations (invoice_id, reason, protocol, canceled_at)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (invoice_id) DO NOTHING",
        )
        .bind(invoice.id())
        .bind(cancellation.reason())
        .bind(cancellation.protocol())
        .bind(cancellation.canceled_at())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn write_files(
    conn: &mut PgConnection,
    invoice_id: Uuid,
    files: &[NewFile],
) -> Result<(), RepositoryError> {
    if files.is_empty() {
        return Ok(());
    }
    let kinds: Vec<&str> = files.iter().map(|file| file.kind.as_str()).collect();
    let content_types: Vec<&str> = files.iter().map(|file| file.kind.content_type()).collect();
    let sizes: Vec<i64> = files.iter().map(|file| file.bytes.len() as i64).collect();
    let digests: Vec<String> = files.iter().map(|file| sha256(&file.bytes)).collect();
    let contents: Vec<&[u8]> = files.iter().map(|file| file.bytes.as_slice()).collect();
    sqlx::query(
        "INSERT INTO fiscal.invoice_files (invoice_id, kind, content_type, size, sha256, content)
         SELECT $1, * FROM UNNEST($2::text[], $3::text[], $4::bigint[], $5::text[], $6::bytea[])
         ON CONFLICT (invoice_id, kind) DO UPDATE SET
           content_type = EXCLUDED.content_type, size = EXCLUDED.size,
           sha256 = EXCLUDED.sha256, content = EXCLUDED.content",
    )
    .bind(invoice_id)
    .bind(&kinds)
    .bind(&content_types)
    .bind(&sizes)
    .bind(&digests)
    .bind(&contents)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[async_trait]
impl InvoiceRepository for PgInvoiceRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Invoice>, RepositoryError> {
        self.one(
            concat!(
                select_invoices!(),
                " WHERE i.company_id = $1 AND i.id = $2 AND i.deleted_at IS NULL"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Invoice>, RepositoryError> {
        self.one(
            concat!(select_invoices!(), " WHERE i.company_id = $1 AND i.id = $2"),
            company_id,
            id,
        )
        .await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &InvoiceFilter,
        page: &PageRequest,
    ) -> Result<Page<Invoice>, RepositoryError> {
        let direction = filter.direction.map(|value| value.as_str());
        let kind = filter.kind.map(|value| value.as_str());
        let status = filter.status.map(|value| value.as_str());
        let operation = filter.operation.map(|value| value.as_str());
        let rows = sqlx::query_as::<_, InvoiceRow>(concat!(
            select_invoices!(),
            filter_invoices!(),
            " ORDER BY i.created_at DESC, i.id DESC LIMIT $10 OFFSET $11"
        ))
        .bind(company_id)
        .bind(direction)
        .bind(kind)
        .bind(status)
        .bind(operation)
        .bind(filter.operation_id)
        .bind(filter.document.as_deref())
        .bind(filter.from)
        .bind(filter.to)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let items = self.assemble(rows).await?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM fiscal.invoices i
             LEFT JOIN fiscal.invoice_operations o ON o.invoice_id = i.id
             LEFT JOIN fiscal.issued_invoices s ON s.invoice_id = i.id",
            filter_invoices!()
        ))
        .bind(company_id)
        .bind(direction)
        .bind(kind)
        .bind(status)
        .bind(operation)
        .bind(filter.operation_id)
        .bind(filter.document.as_deref())
        .bind(filter.from)
        .bind(filter.to)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn issued_for(
        &self,
        company_id: Uuid,
        operation: InvoiceOperation,
    ) -> Result<Vec<Invoice>, RepositoryError> {
        let rows = sqlx::query_as::<_, InvoiceRow>(concat!(
            select_invoices!(),
            " WHERE i.company_id = $1 AND i.direction = 'issued'
                AND o.operation = $2 AND o.operation_id = $3
              ORDER BY i.created_at, i.id"
        ))
        .bind(company_id)
        .bind(operation.kind().as_str())
        .bind(operation.id())
        .fetch_all(&self.pool)
        .await?;
        self.assemble(rows).await
    }

    async fn processing(
        &self,
        company_id: Uuid,
        processing_before: DateTime<Utc>,
    ) -> Result<Vec<Invoice>, RepositoryError> {
        let rows = sqlx::query_as::<_, InvoiceRow>(concat!(
            select_invoices!(),
            " WHERE i.company_id = $1 AND s.status = 'processing' AND s.processing_since < $2
              ORDER BY s.processing_since, i.id"
        ))
        .bind(company_id)
        .bind(processing_before)
        .fetch_all(&self.pool)
        .await?;
        self.assemble(rows).await
    }

    async fn details(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ReceivedDetails>, RepositoryError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query_as::<_, DetailsRow>(
            "SELECT d.invoice_id, d.company_role, d.source, d.signature, d.signature_problem,
                    d.signature_kept_by, d.signature_kept_at, d.protocol_status, d.protocol_number,
                    d.duplicatas,
                    (SELECT count(*) FROM fiscal.invoice_duplicatas u WHERE u.invoice_id = d.invoice_id)
                      AS duplicatas_count,
                    (SELECT coalesce(sum(amount), 0)::bigint FROM fiscal.invoice_duplicatas u
                     WHERE u.invoice_id = d.invoice_id) AS duplicatas_total
             FROM fiscal.received_invoice_details d
             WHERE d.company_id = $1 AND d.invoice_id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                (
                    row.invoice_id,
                    ReceivedDetails {
                        company_role: row.company_role,
                        source: row.source,
                        signature: row.signature,
                        signature_problem: row.signature_problem,
                        signature_kept_by: row.signature_kept_by,
                        signature_kept_at: row.signature_kept_at,
                        protocol_status: row.protocol_status,
                        protocol_number: row.protocol_number,
                        duplicatas: row.duplicatas,
                        duplicatas_count: row.duplicatas_count,
                        duplicatas_total: row.duplicatas_total,
                    },
                )
            })
            .collect())
    }

    async fn linked_operations(
        &self,
        company_id: Uuid,
        operations: &[(OperationKind, Uuid)],
    ) -> Result<Vec<(OperationKind, Uuid)>, RepositoryError> {
        if operations.is_empty() {
            return Ok(Vec::new());
        }
        let kinds: Vec<&str> = operations.iter().map(|(kind, _)| kind.as_str()).collect();
        let ids: Vec<Uuid> = operations.iter().map(|(_, id)| *id).collect();
        let rows: Vec<(String, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT o.operation, o.operation_id
             FROM fiscal.invoice_operations o
             JOIN fiscal.invoices i ON i.id = o.invoice_id
             JOIN UNNEST($2::text[], $3::uuid[]) AS q(operation, operation_id)
               ON q.operation = o.operation AND q.operation_id = o.operation_id
             WHERE i.company_id = $1 AND i.deleted_at IS NULL",
        )
        .bind(company_id)
        .bind(&kinds)
        .bind(&ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(kind, id)| Ok((kind.parse::<OperationKind>().map_err(corrupt)?, id)))
            .collect()
    }

    async fn has_issued(&self, company_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM fiscal.invoices WHERE company_id = $1 AND direction = 'issued')",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn files(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<FileInfo>>, RepositoryError> {
        let rows: Vec<(Uuid, String, String, i64, String)> = sqlx::query_as(
            "SELECT f.invoice_id, f.kind, f.content_type, f.size, f.sha256
             FROM fiscal.invoice_files f
             JOIN fiscal.invoices i ON i.id = f.invoice_id
             WHERE i.company_id = $1 AND f.invoice_id = ANY($2)
               AND (f.storage_key IS NULL OR f.storage_key LIKE 'fiscal/' || i.company_id || '/%')
             ORDER BY f.invoice_id, f.kind",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        let mut files: HashMap<Uuid, Vec<FileInfo>> = HashMap::new();
        for (invoice_id, kind, content_type, size, sha256) in rows {
            files.entry(invoice_id).or_default().push(FileInfo {
                kind: kind.parse::<FileKind>().map_err(corrupt)?,
                content_type,
                size,
                sha256,
            });
        }
        Ok(files)
    }

    async fn file(
        &self,
        company_id: Uuid,
        id: Uuid,
        kind: FileKind,
    ) -> Result<Option<StoredFile>, RepositoryError> {
        let row: Option<(String, i64, String, Option<String>, Option<Vec<u8>>)> = sqlx::query_as(
            "SELECT f.content_type, f.size, f.sha256, f.storage_key,
                        CASE WHEN f.storage_key IS NULL THEN f.content END
                 FROM fiscal.invoice_files f
                 JOIN fiscal.invoices i ON i.id = f.invoice_id
                 WHERE i.company_id = $1 AND f.invoice_id = $2 AND f.kind = $3
                   AND (f.storage_key IS NULL
                        OR f.storage_key LIKE 'fiscal/' || i.company_id || '/%')",
        )
        .bind(company_id)
        .bind(id)
        .bind(kind.as_str())
        .fetch_optional(&self.pool)
        .await?;
        row.map(|(content_type, size, sha256, storage_key, bytes)| {
            let content = match (storage_key, bytes) {
                (Some(key), _) => FileContent::Stored { key },
                (None, Some(bytes)) => FileContent::Inline(bytes),
                (None, None) => {
                    return Err(RepositoryError::Unexpected(
                        "a note's file is in no place".into(),
                    ));
                }
            };
            Ok(StoredFile {
                info: FileInfo {
                    kind,
                    content_type,
                    size,
                    sha256,
                },
                content,
            })
        })
        .transpose()
    }

    async fn register_received(
        &self,
        invoice: &Invoice,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        insert_invoice(&mut tx, invoice).await?;
        write_files(&mut tx, invoice.id(), files).await?;
        let event = note_changed(
            &mut tx,
            &caller_of(action),
            invoice.company_id(),
            invoice.id(),
            false,
            false,
        )
        .await?;
        outbox::enqueue(&mut tx, action, &[event]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn register_issued(
        &self,
        invoice: &Invoice,
        number: i64,
        action: &ActionPerformed,
        guard: &dyn SaleGuard,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        claim_sale(&mut tx, invoice, guard).await?;
        register_in(&mut tx, invoice, number, action).await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(())
    }

    async fn save_retried(
        &self,
        invoice: &Invoice,
        previous: Option<IssueStatus>,
        action: &ActionPerformed,
        guard: &dyn SaleGuard,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        claim_sale(&mut tx, invoice, guard).await?;
        save_in(&mut tx, invoice, previous, &[], action).await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(())
    }

    async fn save(
        &self,
        invoice: &Invoice,
        previous: Option<IssueStatus>,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        save_in(&mut tx, invoice, previous, files, action).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn notes_by_keys(
        &self,
        company_id: Uuid,
        keys: &[shared_kernel::nfe::AccessKey],
    ) -> Result<Vec<KeyedNote>, RepositoryError> {
        keyed_notes(&self.pool, company_id, keys).await
    }

    async fn restore_received(
        &self,
        company_id: Uuid,
        write: &NoteWrite,
        guard: &dyn TitleGuard,
        actions: &[ActionPerformed],
    ) -> Result<NoteOutcome, UseCaseError> {
        let Some(first) = actions.first() else {
            return Err(RepositoryError::Unexpected("a restore needs its audit".into()).into());
        };
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        let applied = apply(&mut tx, &caller_of(first), company_id, write, Some(guard)).await?;
        let NoteOutcome::Written { .. } = applied.outcome else {
            return Ok(applied.outcome);
        };
        let events: Vec<_> = applied.event.into_iter().collect();
        outbox::enqueue(&mut tx, first, &events).await?;
        for action in &actions[1..] {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(applied.outcome)
    }

    async fn save_link(
        &self,
        invoice: &Invoice,
        action: &ActionPerformed,
        guard: &dyn TitleGuard,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        lock_title_link(&mut tx, invoice.id()).await?;
        if invoice.operation().is_some() && guard.holds_title(invoice.id()).await? {
            return Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "invoice_has_title",
                message: HAS_TITLE.to_string(),
            }));
        }
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM fiscal.invoices
             WHERE id = $1 AND company_id = $2 AND direction = 'received' AND deleted_at IS NULL
             FOR UPDATE",
        )
        .bind(invoice.id())
        .bind(invoice.company_id())
        .fetch_optional(&mut *tx)
        .await
        .map_err(RepositoryError::from)?;
        if locked.is_none() {
            return Err(conflict(TABLE).into());
        }
        write_operation(&mut tx, invoice).await?;
        let event = note_changed(
            &mut tx,
            &caller_of(action),
            invoice.company_id(),
            invoice.id(),
            false,
            false,
        )
        .await?;
        outbox::enqueue(&mut tx, action, &[event]).await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(())
    }

    async fn purge(
        &self,
        invoice: &Invoice,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM fiscal.invoices
             WHERE id = $1 AND company_id = $2 AND direction = 'received'
             FOR UPDATE",
        )
        .bind(invoice.id())
        .bind(invoice.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            return Err(conflict(TABLE));
        }
        let event = note_changed(
            &mut tx,
            &caller_of(action),
            invoice.company_id(),
            invoice.id(),
            true,
            false,
        )
        .await?;
        let keys: Vec<String> = sqlx::query_scalar(
            "SELECT storage_key FROM fiscal.invoice_files
             WHERE invoice_id = $1 AND storage_key IS NOT NULL",
        )
        .bind(invoice.id())
        .fetch_all(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM fiscal.invoices WHERE id = $1 AND company_id = $2")
            .bind(invoice.id())
            .bind(invoice.company_id())
            .execute(&mut *tx)
            .await?;
        tombstone(&mut tx, invoice.company_id(), &keys, "owner_purge", None).await?;
        outbox::enqueue(&mut tx, action, &[event]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
    use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
    use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, FARMER_CPF, access_key, date, document, ready_profile, received,
        received_data, tax_profile, tax_rule,
    };
    use crate::enterprise::entities::invoice::IssuedDraft;
    use crate::enterprise::value_objects::destination::Destination;
    use crate::infra::database::customer_tax_profile_repository::PgCustomerTaxProfileRepository;
    use crate::infra::database::fiscal_profile_repository::PgFiscalProfileRepository;
    use crate::infra::database::tax_rule_repository::PgTaxRuleRepository;
    use crate::infra::database::testing::{action, migrate};

    struct Setup {
        company_id: Uuid,
        rule_id: Uuid,
        repository: PgInvoiceRepository,
    }

    struct Unchanged;

    #[async_trait]
    impl SaleGuard for Unchanged {
        async fn unchanged(&self) -> Result<(), UseCaseError> {
            Ok(())
        }
    }

    impl PgInvoiceRepository {
        async fn register_plain(
            &self,
            invoice: &Invoice,
            number: i64,
            action: &ActionPerformed,
        ) -> Result<(), RepositoryError> {
            match self
                .register_issued(invoice, number, action, &Unchanged)
                .await
            {
                Ok(()) => Ok(()),
                Err(UseCaseError::Repository(error)) => Err(error),
                Err(other) => panic!("unexpected {other:?}"),
            }
        }
    }

    async fn setup(pool: &PgPool) -> Setup {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        PgFiscalProfileRepository::new(pool.clone())
            .save(&ready_profile(company_id), &action(company_id))
            .await
            .unwrap();
        let profile = tax_profile(company_id, "Produtor");
        PgCustomerTaxProfileRepository::new(pool.clone())
            .register(&profile, &action(profile.id()))
            .await
            .unwrap();
        let rule = tax_rule(company_id, profile.id(), Destination::InState, None, "5101");
        PgTaxRuleRepository::new(pool.clone())
            .register(&rule, &action(rule.id()))
            .await
            .unwrap();
        Setup {
            company_id,
            rule_id: rule.id(),
            repository: PgInvoiceRepository::new(pool.clone()),
        }
    }

    fn issued(setup: &Setup, number: i64, sale_id: Uuid) -> Invoice {
        Invoice::issued(IssuedDraft {
            company_id: setup.company_id,
            number,
            series: 1,
            issuer_document: document(COMPANY_CNPJ),
            issuer_name: "Cerealista Boa Safra Ltda".to_string(),
            recipient_document: document(FARMER_CPF),
            issued_on: date("2026-10-15"),
            total: 6_500_000,
            sale_id,
            environment: NfeEnvironment::Homologation,
            tax_rule_id: setup.rule_id,
            additional_info: None,
        })
        .unwrap()
    }

    fn answer(step: SefazStep, result: IssueStatus, reference: &str) -> SefazAnswer {
        SefazAnswer {
            step,
            result,
            code: "100".to_string(),
            message: "Autorizado o uso da NF-e".to_string(),
            reference: Some(reference.to_string()),
            answered_at: Utc::now(),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_save_that_waited_for_the_lock_of_another_save_sees_the_status_it_left(pool: PgPool) {
        let setup = setup(&pool).await;
        let mut invoice = issued(&setup, 1, Uuid::now_v7());
        setup
            .repository
            .register_plain(&invoice, 1, &action(invoice.id()))
            .await
            .unwrap();
        invoice.sign(access_key(11)).unwrap();
        setup
            .repository
            .save(
                &invoice,
                Some(IssueStatus::Processing),
                &[],
                &action(invoice.id()),
            )
            .await
            .unwrap();
        invoice
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Rejected,
                "1412600",
            ))
            .unwrap();
        setup
            .repository
            .save(
                &invoice,
                Some(IssueStatus::Processing),
                &[],
                &action(invoice.id()),
            )
            .await
            .unwrap();
        let mut second = invoice.clone();
        second
            .retry(setup.rule_id, date("2026-10-16"), Utc::now(), None)
            .unwrap();

        let mut first = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM fiscal.invoices WHERE id = $1 FOR UPDATE")
            .bind(invoice.id())
            .fetch_one(&mut *first)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE fiscal.issued_invoices SET status = 'processing' WHERE invoice_id = $1",
        )
        .bind(invoice.id())
        .execute(&mut *first)
        .await
        .unwrap();
        let repository = PgInvoiceRepository::new(pool.clone());
        let waiting = tokio::spawn(async move {
            repository
                .save(
                    &second,
                    Some(IssueStatus::Rejected),
                    &[],
                    &action(second.id()),
                )
                .await
        });
        for _ in 0..2_000 {
            let blocked: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if blocked > 0 {
                break;
            }
            tokio::task::yield_now().await;
        }
        first.commit().await.unwrap();

        let result = waiting.await.unwrap();

        assert!(
            matches!(result, Err(RepositoryError::Conflict(_))),
            "the second save passed over a note another save had moved to processing: {result:?}"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_issued_note_takes_its_number_once_and_keeps_its_answers_and_files(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let mut invoice = issued(&setup, 1, sale_id);
        setup
            .repository
            .register_plain(&invoice, 1, &action(invoice.id()))
            .await
            .unwrap();
        let rival = issued(&setup, 1, Uuid::now_v7());
        assert!(matches!(
            setup
                .repository
                .register_plain(&rival, 1, &action(rival.id()))
                .await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "fiscal.profiles.next_number"
        ));

        invoice.sign(access_key(11)).unwrap();
        setup
            .repository
            .save(
                &invoice,
                Some(IssueStatus::Processing),
                &[NewFile {
                    kind: FileKind::SignedXml,
                    bytes: b"<NFe/>".to_vec(),
                }],
                &action(invoice.id()),
            )
            .await
            .unwrap();
        invoice
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Authorized,
                "1412600",
            ))
            .unwrap();
        setup
            .repository
            .save(
                &invoice,
                Some(IssueStatus::Processing),
                &[
                    NewFile {
                        kind: FileKind::AuthorizedXml,
                        bytes: b"<nfeProc/>".to_vec(),
                    },
                    NewFile {
                        kind: FileKind::Danfe,
                        bytes: b"%PDF".to_vec(),
                    },
                ],
                &action(invoice.id()),
            )
            .await
            .unwrap();
        assert!(matches!(
            setup
                .repository
                .save(
                    &invoice,
                    Some(IssueStatus::Processing),
                    &[],
                    &action(invoice.id())
                )
                .await,
            Err(RepositoryError::Conflict(_))
        ));

        let found = setup
            .repository
            .find_by_id(setup.company_id, invoice.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.access_key(), invoice.access_key());
        assert_eq!(found.status(), Some(IssueStatus::Authorized));
        assert_eq!(
            found.issue().unwrap().answers[0].reference.as_deref(),
            Some("1412600")
        );
        assert_eq!(found.operation(), invoice.operation());
        assert_eq!(
            PgFiscalProfileRepository::new(pool.clone())
                .find(setup.company_id)
                .await
                .unwrap()
                .unwrap()
                .next_number(),
            2
        );
        let files = setup
            .repository
            .files(setup.company_id, &[invoice.id()])
            .await
            .unwrap();
        assert_eq!(files[&invoice.id()].len(), 3);
        let danfe = setup
            .repository
            .file(setup.company_id, invoice.id(), FileKind::Danfe)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(danfe.content, FileContent::Inline(b"%PDF".to_vec()));
        assert_eq!(danfe.info.sha256, sha256(b"%PDF"));
        assert!(
            setup
                .repository
                .file(Uuid::now_v7(), invoice.id(), FileKind::Danfe)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            setup
                .repository
                .issued_for(setup.company_id, InvoiceOperation::Sale(sale_id))
                .await
                .unwrap()
                .len(),
            1
        );
        assert!(setup.repository.has_issued(setup.company_id).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn a_cancellation_is_kept_with_its_answer(pool: PgPool) {
        let setup = setup(&pool).await;
        let mut invoice = issued(&setup, 1, Uuid::now_v7());
        setup
            .repository
            .register_plain(&invoice, 1, &action(invoice.id()))
            .await
            .unwrap();
        invoice
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Authorized,
                "1",
            ))
            .unwrap();
        setup
            .repository
            .save(
                &invoice,
                Some(IssueStatus::Processing),
                &[],
                &action(invoice.id()),
            )
            .await
            .unwrap();
        let mut cancel = answer(SefazStep::Cancellation, IssueStatus::Canceled, "135");
        cancel.answered_at += TimeDelta::seconds(1);
        invoice.record_answer(cancel).unwrap();
        invoice
            .cancel(Cancellation::new("Venda desfeita pelo comprador", "135", Utc::now()).unwrap())
            .unwrap();
        setup
            .repository
            .save(
                &invoice,
                Some(IssueStatus::Authorized),
                &[],
                &action(invoice.id()),
            )
            .await
            .unwrap();

        let found = setup
            .repository
            .find_by_id(setup.company_id, invoice.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.status(), Some(IssueStatus::Canceled));
        assert_eq!(found.issue().unwrap().answers.len(), 2);
        assert_eq!(
            found
                .issue()
                .unwrap()
                .cancellation
                .as_ref()
                .unwrap()
                .protocol(),
            "135"
        );
    }

    async fn move_to_bucket(pool: &PgPool, invoice_id: Uuid, kind: &str, key: &str) {
        sqlx::query(
            "UPDATE fiscal.invoice_files SET storage_key = $3, content = NULL
             WHERE invoice_id = $1 AND kind = $2",
        )
        .bind(invoice_id)
        .bind(kind)
        .bind(key)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_received_file_is_read_from_the_database_or_from_its_key_in_the_bucket(pool: PgPool) {
        let setup = setup(&pool).await;
        let invoice = received(setup.company_id, None);
        setup
            .repository
            .register_received(
                &invoice,
                &[
                    NewFile {
                        kind: FileKind::ReceivedXml,
                        bytes: b"<nfeProc/>".to_vec(),
                    },
                    NewFile {
                        kind: FileKind::ReceivedPdf,
                        bytes: b"%PDF-1.7".to_vec(),
                    },
                ],
                &action(invoice.id()),
            )
            .await
            .unwrap();
        let key = format!("fiscal/{}/{}", setup.company_id, Uuid::now_v7());
        move_to_bucket(&pool, invoice.id(), "received_pdf", &key).await;

        let xml = setup
            .repository
            .file(setup.company_id, invoice.id(), FileKind::ReceivedXml)
            .await
            .unwrap()
            .unwrap();
        let pdf = setup
            .repository
            .file(setup.company_id, invoice.id(), FileKind::ReceivedPdf)
            .await
            .unwrap()
            .unwrap();
        let files = setup
            .repository
            .files(setup.company_id, &[invoice.id()])
            .await
            .unwrap();

        assert_eq!(xml.content, FileContent::Inline(b"<nfeProc/>".to_vec()));
        assert_eq!(pdf.content, FileContent::Stored { key });
        assert_eq!(pdf.info.sha256, sha256(b"%PDF-1.7"));
        assert_eq!(pdf.info.size, 8);
        assert_eq!(files[&invoice.id()].len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_key_outside_the_notes_company_folder_is_never_read(pool: PgPool) {
        let setup = setup(&pool).await;
        let invoice = received(setup.company_id, None);
        setup
            .repository
            .register_received(
                &invoice,
                &[NewFile {
                    kind: FileKind::ReceivedPdf,
                    bytes: b"%PDF-1.7".to_vec(),
                }],
                &action(invoice.id()),
            )
            .await
            .unwrap();
        let foreign = format!("fiscal/{}/{}", Uuid::now_v7(), Uuid::now_v7());
        move_to_bucket(&pool, invoice.id(), "received_pdf", &foreign).await;

        assert!(
            setup
                .repository
                .file(setup.company_id, invoice.id(), FileKind::ReceivedPdf)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            setup
                .repository
                .files(setup.company_id, &[invoice.id()])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_database_keeps_every_file_in_one_place_at_least_and_only_received_ones_in_the_bucket(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        let invoice = received(setup.company_id, None);
        setup
            .repository
            .register_received(
                &invoice,
                &[NewFile {
                    kind: FileKind::ReceivedXml,
                    bytes: b"<nfeProc/>".to_vec(),
                }],
                &action(invoice.id()),
            )
            .await
            .unwrap();
        let key = format!("fiscal/{}/{}", setup.company_id, Uuid::now_v7());
        let insert = |kind: &'static str, key: Option<String>, content: Option<&'static [u8]>| {
            let pool = pool.clone();
            let invoice_id = invoice.id();
            async move {
                sqlx::query(
                    "INSERT INTO fiscal.invoice_files
                       (invoice_id, kind, content_type, size, sha256, content, storage_key)
                     VALUES ($1, $2, 'application/xml', 1, repeat('a', 64), $3, $4)",
                )
                .bind(invoice_id)
                .bind(kind)
                .bind(content)
                .bind(key)
                .execute(&pool)
                .await
            }
        };
        let refused = |result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>| match result {
            Err(sqlx::Error::Database(error)) => error.constraint().map(str::to_string),
            other => panic!("{other:?}"),
        };

        assert_eq!(
            refused(insert("received_pdf", None, None).await).as_deref(),
            Some("invoice_files_at_least_one_place")
        );
        assert_eq!(
            refused(insert("authorized_xml", Some(key.clone()), None).await).as_deref(),
            Some("invoice_files_storage_only_received")
        );
        assert_eq!(
            refused(insert("received_pdf", Some("fiscal/x/../y".to_string()), None).await)
                .as_deref(),
            Some("invoice_files_storage_key_format")
        );
        assert_eq!(
            refused(insert("unknown", None, Some(b"x")).await).as_deref(),
            Some("invoice_files_kind_check")
        );
        insert("received_pdf", Some(key.clone()), None)
            .await
            .unwrap();
        insert("received_xml_superseded", Some(key.clone()), Some(b"x"))
            .await
            .unwrap_err();
        let other = format!("fiscal/{}/{}", setup.company_id, Uuid::now_v7());
        insert("received_xml_superseded", Some(other), Some(b"x"))
            .await
            .unwrap();
        let named =
            sqlx::query("UPDATE fiscal.invoice_files SET original_name = '' WHERE invoice_id = $1")
                .bind(invoice.id())
                .execute(&pool)
                .await;
        assert_eq!(
            refused(named).as_deref(),
            Some("invoice_files_original_name_check")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn received_notes_filter_conflict_on_their_key_and_are_purged(pool: PgPool) {
        let setup = setup(&pool).await;
        let purchase = InvoiceOperation::Purchase(Uuid::now_v7());
        let mut linked = received(setup.company_id, Some(purchase));
        setup
            .repository
            .register_received(
                &linked,
                &[NewFile {
                    kind: FileKind::ReceivedXml,
                    bytes: b"<nfeProc/>".to_vec(),
                }],
                &action(linked.id()),
            )
            .await
            .unwrap();
        let twin = received(setup.company_id, None);
        assert!(matches!(
            setup
                .repository
                .register_received(&twin, &[], &action(twin.id()))
                .await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "invoices_access_key_key"
        ));
        let other = Invoice::received(setup.company_id, received_data(2), None).unwrap();
        setup
            .repository
            .register_received(&other, &[], &action(other.id()))
            .await
            .unwrap();
        let page = PageRequest::new(None, None).unwrap();

        let by_operation = setup
            .repository
            .list(
                setup.company_id,
                &InvoiceFilter {
                    operation: Some(OperationKind::Purchase),
                    operation_id: Some(purchase.id()),
                    ..InvoiceFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let by_document = setup
            .repository
            .list(
                setup.company_id,
                &InvoiceFilter {
                    document: Some(FARMER_CPF.to_string()),
                    direction: Some(InvoiceDirection::Received),
                    from: Some(date("2026-10-01")),
                    to: Some(date("2026-10-01")),
                    ..InvoiceFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        assert_eq!(
            by_operation
                .items
                .iter()
                .map(Invoice::id)
                .collect::<Vec<_>>(),
            [linked.id()]
        );
        assert_eq!(by_document.total, 2);
        assert_eq!(by_document.items[0].id(), other.id());

        linked.link(None).unwrap();
        linked.remove().unwrap();
        setup
            .repository
            .save(&linked, None, &[], &action(linked.id()))
            .await
            .unwrap();
        assert!(
            setup
                .repository
                .find_by_id(setup.company_id, linked.id())
                .await
                .unwrap()
                .is_none()
        );
        setup
            .repository
            .register_received(&twin, &[], &action(twin.id()))
            .await
            .unwrap();
        setup
            .repository
            .purge(&linked, &action(linked.id()))
            .await
            .unwrap();
        assert!(
            setup
                .repository
                .find_any(setup.company_id, linked.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn issuers_at_the_same_time_get_each_number_once_with_none_skipped(pool: PgPool) {
        let setup = setup(&pool).await;
        let (company_id, rule_id) = (setup.company_id, setup.rule_id);
        let mut tasks = Vec::new();

        for _ in 0..8 {
            let pool = pool.clone();
            tasks.push(tokio::spawn(async move {
                let profiles = PgFiscalProfileRepository::new(pool.clone());
                let invoices = PgInvoiceRepository::new(pool);
                loop {
                    let number = profiles
                        .find(company_id)
                        .await
                        .unwrap()
                        .unwrap()
                        .next_number();
                    let invoice = Invoice::issued(IssuedDraft {
                        company_id,
                        number,
                        series: 1,
                        issuer_document: document(COMPANY_CNPJ),
                        issuer_name: "Cerealista Boa Safra Ltda".to_string(),
                        recipient_document: document(FARMER_CPF),
                        issued_on: date("2026-10-15"),
                        total: 100,
                        sale_id: Uuid::now_v7(),
                        environment: NfeEnvironment::Homologation,
                        tax_rule_id: rule_id,
                        additional_info: None,
                    })
                    .unwrap();
                    match invoices
                        .register_plain(&invoice, number, &action(invoice.id()))
                        .await
                    {
                        Ok(()) => return number,
                        Err(RepositoryError::Conflict(_)) => continue,
                        Err(other) => panic!("unexpected {other:?}"),
                    }
                }
            }));
        }
        let mut numbers = Vec::new();
        for task in tasks {
            numbers.push(task.await.unwrap());
        }

        numbers.sort();
        assert_eq!(numbers, (1..=8).collect::<Vec<i64>>());
        let next = PgFiscalProfileRepository::new(pool.clone())
            .find(company_id)
            .await
            .unwrap()
            .unwrap()
            .next_number();
        assert_eq!(next, 9);
        let stored: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT number) FROM fiscal.invoices WHERE company_id = $1",
        )
        .bind(company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, 8);
    }

    #[sqlx::test(migrations = false)]
    async fn a_sale_with_a_note_processing_or_authorized_takes_no_second_note(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let mut first = issued(&setup, 1, sale_id);
        setup
            .repository
            .register_plain(&first, 1, &action(first.id()))
            .await
            .unwrap();

        let second = issued(&setup, 2, sale_id);
        let refused = setup
            .repository
            .register_plain(&second, 2, &action(second.id()))
            .await;

        assert!(
            matches!(refused, Err(RepositoryError::Conflict(_))),
            "{refused:?}"
        );
        first
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Rejected,
                "539",
            ))
            .unwrap();
        setup
            .repository
            .save(
                &first,
                Some(IssueStatus::Processing),
                &[],
                &action(first.id()),
            )
            .await
            .unwrap();
        setup
            .repository
            .register_plain(&second, 2, &action(second.id()))
            .await
            .unwrap();
        let next = PgFiscalProfileRepository::new(pool.clone())
            .find(setup.company_id)
            .await
            .unwrap()
            .unwrap()
            .next_number();
        assert_eq!(next, 3);
    }

    #[sqlx::test(migrations = false)]
    async fn a_rolled_back_registration_gives_its_number_back(pool: PgPool) {
        let setup = setup(&pool).await;
        let first = issued(&setup, 1, Uuid::now_v7());
        let twin_of_the_first = issued(&setup, 1, Uuid::now_v7());

        setup
            .repository
            .register_plain(&first, 1, &action(first.id()))
            .await
            .unwrap();
        let refused = setup
            .repository
            .register_plain(&twin_of_the_first, 2, &action(twin_of_the_first.id()))
            .await;

        assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
        let next = PgFiscalProfileRepository::new(pool.clone())
            .find(setup.company_id)
            .await
            .unwrap()
            .unwrap()
            .next_number();
        assert_eq!(next, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn the_database_guards_the_shape_and_the_numbering_of_notes(pool: PgPool) {
        let setup = setup(&pool).await;
        let insert = |direction: &'static str,
                      kind: &'static str,
                      access_key: Option<String>,
                      series: Option<&'static str>,
                      number: &'static str,
                      company_id: Uuid,
                      deleted: bool| {
            let pool = pool.clone();
            async move {
                sqlx::query(
                    "INSERT INTO fiscal.invoices
                       (id, company_id, direction, kind, access_key, number, series,
                        issuer_document, issuer_name, issued_on, total, created_at, deleted_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, '11222333000181', 'X', CURRENT_DATE, 0,
                             now(), CASE WHEN $8 THEN now() END)",
                )
                .bind(Uuid::now_v7())
                .bind(company_id)
                .bind(direction)
                .bind(kind)
                .bind(access_key)
                .bind(number)
                .bind(series)
                .bind(deleted)
                .execute(&pool)
                .await
            }
        };
        let company = setup.company_id;

        assert!(
            insert("issued", "nfe", None, Some("1"), "1", company, false)
                .await
                .is_ok()
        );
        assert!(
            insert("issued", "nfe", None, Some("1"), "1", company, false)
                .await
                .is_err(),
            "the same number twice in a series"
        );
        assert!(
            insert("issued", "nfe", None, Some("2"), "1", company, false)
                .await
                .is_ok(),
            "another series restarts the numbering"
        );
        assert!(
            insert("issued", "nfe", None, Some("1"), "1", Uuid::now_v7(), false)
                .await
                .is_ok(),
            "another company has its own numbering"
        );
        assert!(
            insert("issued", "nfe", None, None, "2", company, false)
                .await
                .is_err(),
            "an issued note has a series"
        );
        assert!(
            insert("issued", "cte", None, Some("1"), "3", company, false)
                .await
                .is_err(),
            "only an NF-e is issued"
        );
        assert!(
            insert("issued", "nfe", None, Some("1"), "4", company, true)
                .await
                .is_err(),
            "an issued note is never removed"
        );
        assert!(
            insert("received", "nfe", None, None, "5", company, false)
                .await
                .is_err(),
            "a received NF-e needs its access key"
        );
        assert!(
            insert("received", "other", None, None, "6", company, false)
                .await
                .is_ok()
        );
        assert!(
            insert(
                "received",
                "nfe",
                Some("123".to_string()),
                None,
                "7",
                company,
                false
            )
            .await
            .is_err(),
            "an access key has forty-four digits"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_notes_processing_for_longer_than_asked(pool: PgPool) {
        let setup = setup(&pool).await;
        let invoice = issued(&setup, 1, Uuid::now_v7());
        setup
            .repository
            .register_plain(&invoice, 1, &action(invoice.id()))
            .await
            .unwrap();

        assert!(
            setup
                .repository
                .processing(setup.company_id, Utc::now() - TimeDelta::minutes(2))
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            setup
                .repository
                .processing(setup.company_id, Utc::now() + TimeDelta::minutes(1))
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_database_keeps_one_note_processing_or_authorized_per_sale(pool: PgPool) {
        let setup = setup(&pool).await;
        let first = issued(&setup, 1, Uuid::now_v7());
        let second = issued(&setup, 2, Uuid::now_v7());
        for invoice in [&first, &second] {
            let number = invoice.number().parse().unwrap();
            setup
                .repository
                .register_plain(invoice, number, &action(invoice.id()))
                .await
                .unwrap();
        }

        let refused = sqlx::query(
            "UPDATE fiscal.issued_invoices
             SET sale_id = (SELECT sale_id FROM fiscal.issued_invoices WHERE invoice_id = $1)
             WHERE invoice_id = $2",
        )
        .bind(first.id())
        .bind(second.id())
        .execute(&pool)
        .await;

        match refused {
            Err(sqlx::Error::Database(error)) => {
                assert_eq!(error.constraint(), Some(ACTIVE_SALE_CONFLICT));
            }
            other => panic!("expected the unique index, got {other:?}"),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn registrations_at_the_same_time_for_one_sale_let_exactly_one_through(pool: PgPool) {
        let setup = setup(&pool).await;
        let (company_id, rule_id) = (setup.company_id, setup.rule_id);
        let sale_id = Uuid::now_v7();
        let mut tasks = Vec::new();

        for _ in 0..8 {
            let pool = pool.clone();
            tasks.push(tokio::spawn(async move {
                let profiles = PgFiscalProfileRepository::new(pool.clone());
                let invoices = PgInvoiceRepository::new(pool);
                loop {
                    let number = profiles
                        .find(company_id)
                        .await
                        .unwrap()
                        .unwrap()
                        .next_number();
                    let invoice = Invoice::issued(IssuedDraft {
                        company_id,
                        number,
                        series: 1,
                        issuer_document: document(COMPANY_CNPJ),
                        issuer_name: "Cerealista Boa Safra Ltda".to_string(),
                        recipient_document: document(FARMER_CPF),
                        issued_on: date("2026-10-15"),
                        total: 100,
                        sale_id,
                        environment: NfeEnvironment::Homologation,
                        tax_rule_id: rule_id,
                        additional_info: None,
                    })
                    .unwrap();
                    match invoices
                        .register_plain(&invoice, number, &action(invoice.id()))
                        .await
                    {
                        Ok(()) => return true,
                        Err(RepositoryError::Conflict(name)) if name == ACTIVE_SALE_CONFLICT => {
                            return false;
                        }
                        Err(RepositoryError::Conflict(_)) => continue,
                        Err(other) => panic!("unexpected {other:?}"),
                    }
                }
            }));
        }
        let mut winners = 0;
        for task in tasks {
            if task.await.unwrap() {
                winners += 1;
            }
        }

        assert_eq!(winners, 1);
        let next = PgFiscalProfileRepository::new(pool.clone())
            .find(company_id)
            .await
            .unwrap()
            .unwrap()
            .next_number();
        assert_eq!(next, 2);
        let stored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM fiscal.invoices WHERE company_id = $1 AND direction = 'issued'",
        )
        .bind(company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_authorized_note_holds_its_sale_and_a_canceled_one_frees_it(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let mut first = issued(&setup, 1, sale_id);
        setup
            .repository
            .register_plain(&first, 1, &action(first.id()))
            .await
            .unwrap();
        first
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Authorized,
                "141260000000001",
            ))
            .unwrap();
        setup
            .repository
            .save(
                &first,
                Some(IssueStatus::Processing),
                &[],
                &action(first.id()),
            )
            .await
            .unwrap();
        let second = issued(&setup, 2, sale_id);

        let held = setup
            .repository
            .register_plain(&second, 2, &action(second.id()))
            .await;

        assert!(
            matches!(&held, Err(RepositoryError::Conflict(name)) if name == ACTIVE_SALE_CONFLICT),
            "{held:?}"
        );
        let mut canceled = answer(SefazStep::Cancellation, IssueStatus::Canceled, "135");
        canceled.answered_at += TimeDelta::seconds(1);
        first.record_answer(canceled).unwrap();
        first
            .cancel(Cancellation::new("Venda desfeita pelo comprador", "135", Utc::now()).unwrap())
            .unwrap();
        setup
            .repository
            .save(
                &first,
                Some(IssueStatus::Authorized),
                &[],
                &action(first.id()),
            )
            .await
            .unwrap();
        setup
            .repository
            .register_plain(&second, 2, &action(second.id()))
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_rejected_note_is_not_revived_while_another_note_of_its_sale_is_active(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let mut rejected = issued(&setup, 1, sale_id);
        setup
            .repository
            .register_plain(&rejected, 1, &action(rejected.id()))
            .await
            .unwrap();
        rejected
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Rejected,
                "539",
            ))
            .unwrap();
        setup
            .repository
            .save(
                &rejected,
                Some(IssueStatus::Processing),
                &[],
                &action(rejected.id()),
            )
            .await
            .unwrap();
        let active = issued(&setup, 2, sale_id);
        setup
            .repository
            .register_plain(&active, 2, &action(active.id()))
            .await
            .unwrap();
        rejected
            .retry(setup.rule_id, date("2026-10-16"), Utc::now(), None)
            .unwrap();

        let revived = setup
            .repository
            .save(
                &rejected,
                Some(IssueStatus::Rejected),
                &[],
                &action(rejected.id()),
            )
            .await;

        assert!(
            matches!(&revived, Err(RepositoryError::Conflict(name)) if name == ACTIVE_SALE_CONFLICT),
            "{revived:?}"
        );
        let stored = setup
            .repository
            .find_by_id(setup.company_id, rejected.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Rejected));
    }

    #[sqlx::test(migrations = false)]
    async fn an_issued_note_keeps_the_users_additional_information(pool: PgPool) {
        let setup = setup(&pool).await;
        let invoice = Invoice::issued(IssuedDraft {
            company_id: setup.company_id,
            number: 1,
            series: 1,
            issuer_document: document(COMPANY_CNPJ),
            issuer_name: "Cerealista Boa Safra Ltda".to_string(),
            recipient_document: document(FARMER_CPF),
            issued_on: date("2026-10-15"),
            total: 6_500_000,
            sale_id: Uuid::now_v7(),
            environment: NfeEnvironment::Production,
            tax_rule_id: setup.rule_id,
            additional_info: Some("Pedido 123".to_string()),
        })
        .unwrap();

        setup
            .repository
            .register_plain(&invoice, 1, &action(invoice.id()))
            .await
            .unwrap();

        let found = setup
            .repository
            .find_by_id(setup.company_id, invoice.id())
            .await
            .unwrap()
            .unwrap();
        let issue = found.issue().unwrap();
        assert_eq!(issue.additional_info.as_deref(), Some("Pedido 123"));
        assert_eq!(issue.environment, NfeEnvironment::Production);
    }

    fn on_basis(setup: &Setup, number: i64, sale_id: Uuid, basis: NoteBasis) -> Invoice {
        Invoice::issued_on_basis(
            IssuedDraft {
                company_id: setup.company_id,
                number,
                series: 1,
                issuer_document: document(COMPANY_CNPJ),
                issuer_name: "Cerealista Boa Safra Ltda".to_string(),
                recipient_document: document(FARMER_CPF),
                issued_on: date("2026-10-15"),
                total: 2_600_000,
                sale_id,
                environment: NfeEnvironment::Homologation,
                tax_rule_id: setup.rule_id,
                additional_info: None,
            },
            basis,
        )
        .unwrap()
    }

    struct Refusing;

    #[async_trait]
    impl SaleGuard for Refusing {
        async fn unchanged(&self) -> Result<(), UseCaseError> {
            Err(UseCaseError::Conflict {
                code: "sale_changed",
                message: "A venda mudou enquanto a nota era montada. Monte a nota de novo."
                    .to_string(),
            })
        }
    }

    struct Gate {
        reached: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
        release: std::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    }

    impl Gate {
        fn new() -> (
            Self,
            tokio::sync::oneshot::Receiver<()>,
            tokio::sync::oneshot::Sender<()>,
        ) {
            let (reached_tx, reached_rx) = tokio::sync::oneshot::channel();
            let (release_tx, release_rx) = tokio::sync::oneshot::channel();
            (
                Self {
                    reached: std::sync::Mutex::new(Some(reached_tx)),
                    release: std::sync::Mutex::new(Some(release_rx)),
                },
                reached_rx,
                release_tx,
            )
        }
    }

    #[async_trait]
    impl SaleGuard for Gate {
        async fn unchanged(&self) -> Result<(), UseCaseError> {
            let reached = self.reached.lock().unwrap().take();
            if let Some(reached) = reached {
                let _ = reached.send(());
            }
            let release = self.release.lock().unwrap().take();
            if let Some(release) = release {
                let _ = release.await;
            }
            Ok(())
        }
    }

    async fn key_is_free(pool: &PgPool, company_id: Uuid, sale_id: Uuid) -> bool {
        let mut tx = pool.begin().await.unwrap();
        let free: bool =
            sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended($1, 0))")
                .bind(locks::sale_notes(company_id, sale_id))
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        tx.rollback().await.unwrap();
        free
    }

    fn rule_code(result: Result<(), UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule { code, .. })) => code,
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_issued_note_keeps_its_basis_and_part(pool: PgPool) {
        let setup = setup(&pool).await;
        let contract = Uuid::now_v7();
        let by_ticket = issued(&setup, 1, Uuid::now_v7());
        let by_sacas = on_basis(
            &setup,
            2,
            Uuid::now_v7(),
            NoteBasis::Sacas {
                contract_id: Some(contract),
            },
        );
        setup
            .repository
            .register_plain(&by_ticket, 1, &action(by_ticket.id()))
            .await
            .unwrap();
        setup
            .repository
            .register_plain(&by_sacas, 2, &action(by_sacas.id()))
            .await
            .unwrap();

        let ticket = setup
            .repository
            .find_by_id(setup.company_id, by_ticket.id())
            .await
            .unwrap()
            .unwrap();
        let sacas = setup
            .repository
            .find_by_id(setup.company_id, by_sacas.id())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(ticket.basis(), Some(NoteBasis::Ticket));
        assert_eq!(
            sacas.basis(),
            Some(NoteBasis::Sacas {
                contract_id: Some(contract)
            })
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_basis_rules_refuse_under_the_key_before_a_number_is_taken(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let contract = Uuid::now_v7();
        let part = NoteBasis::Sacas {
            contract_id: Some(contract),
        };
        let first = on_basis(&setup, 1, sale_id, part);
        setup
            .repository
            .register_plain(&first, 1, &action(first.id()))
            .await
            .unwrap();

        let same_part = on_basis(&setup, 2, sale_id, part);
        let by_ticket = issued(&setup, 2, sale_id);
        let same = setup
            .repository
            .register_issued(&same_part, 2, &action(same_part.id()), &Unchanged)
            .await;
        let ticket = setup
            .repository
            .register_issued(&by_ticket, 2, &action(by_ticket.id()), &Unchanged)
            .await;

        assert_eq!(rule_code(same), "sale_part_already_invoiced");
        assert_eq!(rule_code(ticket), "sale_note_basis_conflict");
        let next = PgFiscalProfileRepository::new(pool.clone())
            .find(setup.company_id)
            .await
            .unwrap()
            .unwrap()
            .next_number();
        assert_eq!(next, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn until_the_index_swap_a_second_part_is_refused_as_already_invoiced(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let first = on_basis(
            &setup,
            1,
            sale_id,
            NoteBasis::Sacas {
                contract_id: Some(Uuid::now_v7()),
            },
        );
        setup
            .repository
            .register_plain(&first, 1, &action(first.id()))
            .await
            .unwrap();
        let other_part = on_basis(&setup, 2, sale_id, NoteBasis::Sacas { contract_id: None });

        let refused = setup
            .repository
            .register_plain(&other_part, 2, &action(other_part.id()))
            .await;

        assert!(
            matches!(&refused, Err(RepositoryError::Conflict(name)) if name == ACTIVE_SALE_CONFLICT),
            "{refused:?}"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_sale_changed_under_the_key_writes_nothing(pool: PgPool) {
        let setup = setup(&pool).await;
        let note = issued(&setup, 1, Uuid::now_v7());

        let refused = setup
            .repository
            .register_issued(&note, 1, &action(note.id()), &Refusing)
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Conflict {
                code: "sale_changed",
                ..
            })
        ));
        assert!(
            setup
                .repository
                .find_by_id(setup.company_id, note.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(key_is_free(&pool, setup.company_id, note_sale(&note)).await);
    }

    fn note_sale(invoice: &Invoice) -> Uuid {
        match invoice.operation() {
            Some(InvoiceOperation::Sale(sale_id)) => sale_id,
            other => panic!("not a sale note: {other:?}"),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_issue_waits_for_a_sale_change_holding_the_key_before_reading_the_sale(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let note = issued(&setup, 1, sale_id);
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(locks::sale_notes(setup.company_id, sale_id))
            .execute(&mut *holder)
            .await
            .unwrap();
        let (gate, mut reached, release) = Gate::new();
        let repository = PgInvoiceRepository::new(pool.clone());
        let issuing = tokio::spawn(async move {
            repository
                .register_issued(&note, 1, &action(note.id()), &gate)
                .await
        });

        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(reached.try_recv().is_err());
        holder.commit().await.unwrap();
        reached.await.unwrap();
        release.send(()).unwrap();

        issuing.await.unwrap().unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_key_is_held_from_the_sale_re_read_through_the_processing_commit(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let note = issued(&setup, 1, sale_id);
        let id = note.id();
        let (gate, reached, release) = Gate::new();
        let repository = PgInvoiceRepository::new(pool.clone());
        let issuing = tokio::spawn(async move {
            repository
                .register_issued(&note, 1, &action(note.id()), &gate)
                .await
        });

        reached.await.unwrap();
        assert!(!key_is_free(&pool, setup.company_id, sale_id).await);
        release.send(()).unwrap();
        issuing.await.unwrap().unwrap();

        assert!(key_is_free(&pool, setup.company_id, sale_id).await);
        let saved = setup
            .repository
            .find_by_id(setup.company_id, id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.status(), Some(IssueStatus::Processing));
    }

    async fn rejected_on(setup: &Setup, number: i64, sale_id: Uuid, basis: NoteBasis) -> Invoice {
        let mut note = on_basis(setup, number, sale_id, basis);
        setup
            .repository
            .register_plain(&note, number, &action(note.id()))
            .await
            .unwrap();
        note.record_answer(answer(
            SefazStep::Transmission,
            IssueStatus::Rejected,
            "539",
        ))
        .unwrap();
        setup
            .repository
            .save(
                &note,
                Some(IssueStatus::Processing),
                &[],
                &action(note.id()),
            )
            .await
            .unwrap();
        note
    }

    #[sqlx::test(migrations = false)]
    async fn a_retry_is_refused_once_its_part_has_another_live_note(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let part = NoteBasis::Sacas { contract_id: None };
        let rejected = rejected_on(&setup, 1, sale_id, part).await;
        let rival = on_basis(&setup, 2, sale_id, part);
        setup
            .repository
            .register_plain(&rival, 2, &action(rival.id()))
            .await
            .unwrap();
        let mut retried = rejected.clone();
        retried
            .retry(setup.rule_id, date("2026-10-16"), Utc::now(), None)
            .unwrap();

        let result = setup
            .repository
            .save_retried(
                &retried,
                Some(IssueStatus::Rejected),
                &action(retried.id()),
                &Unchanged,
            )
            .await;

        assert_eq!(rule_code(result), "sale_part_already_invoiced");
        let stored = setup
            .repository
            .find_by_id(setup.company_id, rejected.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Rejected));
    }

    #[sqlx::test(migrations = false)]
    async fn a_retry_holds_the_key_from_the_sale_re_read_through_the_processing_commit(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let rejected = rejected_on(
            &setup,
            1,
            sale_id,
            NoteBasis::Sacas {
                contract_id: Some(Uuid::now_v7()),
            },
        )
        .await;
        let mut retried = rejected.clone();
        retried
            .retry(setup.rule_id, date("2026-10-16"), Utc::now(), None)
            .unwrap();
        let (gate, reached, release) = Gate::new();
        let repository = PgInvoiceRepository::new(pool.clone());
        let retrying = tokio::spawn(async move {
            repository
                .save_retried(
                    &retried,
                    Some(IssueStatus::Rejected),
                    &action(retried.id()),
                    &gate,
                )
                .await
        });

        reached.await.unwrap();
        assert!(!key_is_free(&pool, setup.company_id, sale_id).await);
        release.send(()).unwrap();
        retrying.await.unwrap().unwrap();

        assert!(key_is_free(&pool, setup.company_id, sale_id).await);
        let stored = setup
            .repository
            .find_by_id(setup.company_id, rejected.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Processing));
    }

    #[sqlx::test(migrations = false)]
    async fn the_sale_notes_query_answers_the_live_notes_with_their_basis(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let contract = Uuid::now_v7();
        let live = on_basis(
            &setup,
            1,
            sale_id,
            NoteBasis::Sacas {
                contract_id: Some(contract),
            },
        );
        setup
            .repository
            .register_plain(&live, 1, &action(live.id()))
            .await
            .unwrap();
        let elsewhere = issued(&setup, 2, Uuid::now_v7());
        setup
            .repository
            .register_plain(&elsewhere, 2, &action(elsewhere.id()))
            .await
            .unwrap();

        let notes =
            super::super::public_queries::find_sale_notes(&pool, setup.company_id, &[sale_id])
                .await
                .unwrap();
        let other_company =
            super::super::public_queries::find_sale_notes(&pool, Uuid::now_v7(), &[sale_id])
                .await
                .unwrap();

        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].invoice_id, live.id());
        assert_eq!(notes[0].basis, "sacas");
        assert_eq!(notes[0].part_contract_id, Some(contract));
        assert_eq!(notes[0].status, "processing");
        assert!(other_company.is_empty());
    }
    async fn second_company(pool: &PgPool) -> Setup {
        let company_id = Uuid::now_v7();
        PgFiscalProfileRepository::new(pool.clone())
            .save(&ready_profile(company_id), &action(company_id))
            .await
            .unwrap();
        let profile = tax_profile(company_id, "Produtor");
        PgCustomerTaxProfileRepository::new(pool.clone())
            .register(&profile, &action(profile.id()))
            .await
            .unwrap();
        let rule = tax_rule(company_id, profile.id(), Destination::InState, None, "5101");
        PgTaxRuleRepository::new(pool.clone())
            .register(&rule, &action(rule.id()))
            .await
            .unwrap();
        Setup {
            company_id,
            rule_id: rule.id(),
            repository: PgInvoiceRepository::new(pool.clone()),
        }
    }

    async fn next_of(pool: &PgPool, company_id: Uuid) -> i64 {
        PgFiscalProfileRepository::new(pool.clone())
            .find(company_id)
            .await
            .unwrap()
            .unwrap()
            .next_number()
    }

    #[sqlx::test(migrations = false)]
    async fn the_interim_refusal_of_a_second_part_takes_no_number_and_stores_nothing(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let first = on_basis(
            &setup,
            1,
            sale_id,
            NoteBasis::Sacas {
                contract_id: Some(Uuid::now_v7()),
            },
        );
        setup
            .repository
            .register_issued(&first, 1, &action(first.id()), &Unchanged)
            .await
            .unwrap();
        let other_part = on_basis(&setup, 2, sale_id, NoteBasis::Sacas { contract_id: None });

        let refused = setup
            .repository
            .register_issued(&other_part, 2, &action(other_part.id()), &Unchanged)
            .await;

        assert!(
            matches!(&refused, Err(UseCaseError::Repository(RepositoryError::Conflict(name))) if name == ACTIVE_SALE_CONFLICT),
            "{refused:?}"
        );
        assert_eq!(next_of(&pool, setup.company_id).await, 2);
        let stored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM fiscal.invoices WHERE company_id = $1 AND direction = 'issued'",
        )
        .bind(setup.company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, 1);
        assert!(key_is_free(&pool, setup.company_id, sale_id).await);
    }

    #[sqlx::test(migrations = false)]
    async fn the_key_held_for_one_company_never_blocks_the_same_sale_id_of_another(pool: PgPool) {
        let first = setup(&pool).await;
        let second = second_company(&pool).await;
        let sale_id = Uuid::now_v7();
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(locks::sale_notes(first.company_id, sale_id))
            .execute(&mut *holder)
            .await
            .unwrap();
        let other = on_basis(&second, 1, sale_id, NoteBasis::Sacas { contract_id: None });

        let registered = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            second
                .repository
                .register_issued(&other, 1, &action(other.id()), &Unchanged),
        )
        .await;
        holder.rollback().await.unwrap();

        assert!(matches!(registered, Ok(Ok(()))), "{registered:?}");
        let seen =
            super::super::public_queries::find_sale_notes(&pool, second.company_id, &[sale_id])
                .await
                .unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].invoice_id, other.id());
    }

    #[sqlx::test(migrations = false)]
    async fn parts_of_one_sale_registered_at_the_same_time_let_exactly_one_through(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let mut tasks = Vec::new();
        for index in 0..6 {
            let pool = pool.clone();
            let (company_id, rule_id) = (setup.company_id, setup.rule_id);
            tasks.push(tokio::spawn(async move {
                let repository = PgInvoiceRepository::new(pool);
                let contract_id = (index % 2 == 0).then(Uuid::now_v7);
                let invoice = Invoice::issued_on_basis(
                    IssuedDraft {
                        company_id,
                        number: 1,
                        series: 1,
                        issuer_document: document(COMPANY_CNPJ),
                        issuer_name: "Cerealista Boa Safra Ltda".to_string(),
                        recipient_document: document(FARMER_CPF),
                        issued_on: date("2026-10-15"),
                        total: 100,
                        sale_id,
                        environment: NfeEnvironment::Homologation,
                        tax_rule_id: rule_id,
                        additional_info: None,
                    },
                    NoteBasis::Sacas { contract_id },
                )
                .unwrap();
                match repository
                    .register_issued(&invoice, 1, &action(invoice.id()), &Unchanged)
                    .await
                {
                    Ok(()) => (true, None),
                    Err(UseCaseError::Repository(RepositoryError::Conflict(name))) => {
                        (false, Some(name))
                    }
                    Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                        code, ..
                    })) => (false, Some(code.to_string())),
                    Err(other) => panic!("unexpected {other:?}"),
                }
            }));
        }
        let mut winners = 0;
        for task in tasks {
            let (won, _) = tokio::time::timeout(std::time::Duration::from_secs(20), task)
                .await
                .expect("no deadlock")
                .unwrap();
            if won {
                winners += 1;
            }
        }

        assert_eq!(winners, 1);
        assert_eq!(next_of(&pool, setup.company_id).await, 2);
    }
}
