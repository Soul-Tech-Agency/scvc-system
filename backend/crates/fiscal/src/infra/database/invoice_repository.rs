use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use sha2::{Digest, Sha256};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::idempotency::{self, Attempt, Stored};
use shared_kernel::nfe::Duplicata;
use shared_kernel::value_objects::Document;
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::import_repository::{keyed_notes, tombstone};
use super::note_writes::{
    apply, caller_of, lock_title_link, mark_late, month_closed, note_changed, refuse_closed, retype,
};
use super::numbering::{HIGHEST_ISSUED_NUMBER, NEXT_FREE_NUMBER};
use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use super::{INBOX, conflict, corrupt};
use super::{correction_writes, ticket_writes, voiding_writes};
use crate::application::ports::closed_months::ClosedMonths;
use crate::application::repositories::traits::import_repository::{
    KeyedNote, NoteOutcome, NoteWrite, TitleGuard,
};
use crate::application::repositories::traits::invoice_repository::{
    ACTIVE_SALE_CONFLICT, FileContent, FileInfo, InvoiceFilter, InvoiceRepository, NewFile,
    NoteTicket, RULE_CHANGED_CONFLICT, ReceivedDetails, StoredFile, check_expected_link,
};
use crate::enterprise::entities::correction::InvoiceCorrection;
use crate::enterprise::entities::invoice::{
    Cancellation, Invoice, InvoiceRecord, IssueData, SefazAnswer, UnansweredCancellation,
};
use crate::enterprise::entities::number_voiding::{NumberRange, NumberVoiding};
use crate::enterprise::value_objects::access_key::AccessKey;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceDirection, InvoiceKind, InvoiceOperation, IssueStatus, OperationKind,
    SefazStep,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::vehicle::{NoteVehicle, VehicleRole, VehicleUf, plate_key};

const TABLE: &str = "fiscal.invoices";

macro_rules! select_invoices {
    () => {
        "SELECT i.id, i.company_id, i.direction, i.kind, i.access_key, i.number, i.series,
                i.issuer_document, i.issuer_name, i.recipient_document, i.issued_on, i.total,
                i.created_at, i.deleted_at, o.operation, o.operation_id, s.status, s.environment,
                s.tax_rule_id, s.tax_rule_version_id, s.processing_since, s.additional_info,
                c.reason, c.protocol,
                c.canceled_at, s.unanswered_cancel_reason, s.unanswered_cancel_sent_at,
                s.unanswered_cancel_failed_queries, s.unanswered_cancel_queried_at
         FROM fiscal.invoices i
         LEFT JOIN fiscal.invoice_operations o ON o.invoice_id = i.id
         LEFT JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
         LEFT JOIN fiscal.invoice_cancellations c ON c.invoice_id = i.id"
    };
}

macro_rules! filter_invoices {
    () => {
        " WHERE i.company_id = $1
            AND ($2::text IS NULL OR i.direction = $2)
            AND ($3::text IS NULL OR i.kind = $3)
            AND ($4::text IS NULL OR s.status = $4)
            AND ($5::text IS NULL OR o.operation = $5)
            AND ($6::uuid IS NULL OR o.operation_id = $6)
            AND ($7::text IS NULL OR i.issuer_document = $7 OR i.recipient_document = $7)
            AND ($8::date IS NULL OR i.issued_on >= $8)
            AND ($9::date IS NULL OR i.issued_on <= $9)
            AND ($10::uuid IS NULL OR EXISTS (
                  SELECT 1 FROM fiscal.invoice_tickets t
                  WHERE t.company_id = $1 AND t.ticket_id = $10 AND t.invoice_id = i.id))"
    };
}

macro_rules! list_invoices {
    ($kept:literal) => {
        concat!(
            select_invoices!(),
            filter_invoices!(),
            $kept,
            " ORDER BY i.created_at DESC, i.id DESC LIMIT $11 OFFSET $12"
        )
    };
}

macro_rules! count_invoices {
    ($kept:literal) => {
        concat!(
            "SELECT count(*) FROM fiscal.invoices i
             LEFT JOIN fiscal.invoice_operations o ON o.invoice_id = i.id
             LEFT JOIN fiscal.issued_invoices s ON s.invoice_id = i.id",
            filter_invoices!(),
            $kept
        )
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
    tax_rule_version_id: Option<Uuid>,
    processing_since: Option<DateTime<Utc>>,
    additional_info: Option<String>,
    reason: Option<String>,
    protocol: Option<String>,
    canceled_at: Option<DateTime<Utc>>,
    unanswered_cancel_reason: Option<String>,
    unanswered_cancel_sent_at: Option<DateTime<Utc>>,
    unanswered_cancel_failed_queries: Option<i32>,
    unanswered_cancel_queried_at: Option<DateTime<Utc>>,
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

#[derive(sqlx::FromRow)]
struct VehicleRow {
    invoice_id: Uuid,
    role: String,
    plate: String,
    uf: String,
}

impl VehicleRow {
    fn into_vehicle(self) -> Result<NoteVehicle, RepositoryError> {
        Ok(NoteVehicle {
            role: self.role.parse::<VehicleRole>().map_err(corrupt)?,
            uf: VehicleUf::new(&self.plate, &self.uf).map_err(corrupt)?,
            plate: self.plate,
        })
    }
}

impl InvoiceRow {
    fn into_invoice(
        self,
        answers: Vec<SefazAnswer>,
        vehicles: Vec<NoteVehicle>,
    ) -> Result<Invoice, RepositoryError> {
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
            self.tax_rule_version_id,
            self.processing_since,
        ) {
            (
                Some(status),
                Some(environment),
                Some(tax_rule_id),
                Some(tax_rule_version_id),
                Some(processing_since),
            ) => Some(IssueData {
                status: status.parse::<IssueStatus>().map_err(corrupt)?,
                environment: environment.parse::<NfeEnvironment>().map_err(corrupt)?,
                tax_rule_id,
                tax_rule_version_id,
                processing_since,
                answers,
                cancellation,
                additional_info: self.additional_info,
                unanswered_cancellation: match (
                    self.unanswered_cancel_reason,
                    self.unanswered_cancel_sent_at,
                ) {
                    (Some(reason), Some(sent_at)) => Some(UnansweredCancellation {
                        reason,
                        sent_at,
                        failed_queries: self.unanswered_cancel_failed_queries.unwrap_or(0),
                        queried_at: self.unanswered_cancel_queried_at,
                    }),
                    _ => None,
                },
                vehicles,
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

/// Taken in its own statement, so that the next one sees the voidings of who held it.
async fn lock_counters(conn: &mut PgConnection, company_id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query("SELECT 1 FROM fiscal.profiles WHERE company_id = $1 FOR UPDATE")
        .bind(company_id)
        .execute(conn)
        .await?;
    Ok(())
}

pub struct PgInvoiceRepository {
    pool: PgPool,
    closed_months: Option<Arc<dyn ClosedMonths>>,
}

impl PgInvoiceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            closed_months: None,
        }
    }

    pub fn with_closed_months(mut self, closed_months: Arc<dyn ClosedMonths>) -> Self {
        self.closed_months = Some(closed_months);
        self
    }

    async fn store(
        &self,
        invoice: &Invoice,
        previous: Option<IssueStatus>,
        marked_at: Option<Option<DateTime<Utc>>>,
        unsent: Option<&Invoice>,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        refuse_closed(
            &mut tx,
            self.closed_months.as_deref(),
            invoice.company_id(),
            invoice.id(),
            Some(invoice.issued_on()),
        )
        .await?;
        if invoice.deleted_at().is_some() {
            lock_title_link(&mut tx, invoice.id()).await?;
        }
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM fiscal.invoices
             WHERE id = $1 AND company_id = $2
             FOR UPDATE",
        )
        .bind(invoice.id())
        .bind(invoice.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            return Err(conflict(TABLE));
        }
        let stored: Option<(String, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT status, unanswered_cancel_sent_at FROM fiscal.issued_invoices
             WHERE invoice_id = $1
             FOR UPDATE",
        )
        .bind(invoice.id())
        .fetch_optional(&mut *tx)
        .await?;
        if stored.as_ref().map(|(status, _)| status.as_str())
            != previous.map(|status| status.as_str())
        {
            return Err(conflict(TABLE));
        }
        if let Some(marked_at) = marked_at
            && stored.and_then(|(_, stored)| stored) != marked_at
        {
            return Err(conflict(TABLE));
        }
        if let Some(read) = unsent {
            let as_read: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                   SELECT 1 FROM fiscal.invoices i
                   JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
                   WHERE i.id = $1 AND i.access_key IS NOT DISTINCT FROM $2
                     AND s.processing_since = $3)",
            )
            .bind(read.id())
            .bind(read.access_key().map(AccessKey::as_str))
            .bind(read.issue().map(|issue| issue.processing_since))
            .fetch_one(&mut *tx)
            .await?;
            if !as_read {
                return Err(conflict(TABLE));
            }
        }
        if previous == Some(IssueStatus::Rejected) {
            check_rule_revision(&mut tx, invoice).await?;
            number_is_free(&mut tx, invoice).await?;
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
        .execute(&mut *tx)
        .await?;
        if invoice.deleted_at().is_some() {
            leave_only_the_purchase(&mut tx, invoice.id()).await?;
            ticket_writes::untie(&mut tx, invoice.id()).await?;
        } else {
            write_operation(&mut tx, invoice).await?;
        }
        write_issue(&mut tx, invoice).await?;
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
        let mut vehicles: HashMap<Uuid, Vec<NoteVehicle>> = HashMap::new();
        if !ids.is_empty() {
            let rows = sqlx::query_as::<_, VehicleRow>(
                "SELECT invoice_id, role, plate, uf
                 FROM fiscal.invoice_vehicles
                 WHERE invoice_id = ANY($1)
                 ORDER BY invoice_id, position",
            )
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?;
            for row in rows {
                let invoice_id = row.invoice_id;
                vehicles
                    .entry(invoice_id)
                    .or_default()
                    .push(row.into_vehicle()?);
            }
        }
        rows.into_iter()
            .map(|row| {
                let mine = answers.remove(&row.id).unwrap_or_default();
                let carried = vehicles.remove(&row.id).unwrap_or_default();
                row.into_invoice(mine, carried)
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
            issuer_name, recipient_document, issued_on, total, created_at, deleted_at,
            environment)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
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
    .bind(invoice.issue().map(|issue| issue.environment.as_str()))
    .execute(&mut *conn)
    .await?;
    write_operation(conn, invoice).await
}

/// The operation a received note is linked to, with its row locked; a conflict when it is gone.
async fn locked_link(
    conn: &mut PgConnection,
    invoice: &Invoice,
) -> Result<Option<Uuid>, RepositoryError> {
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM fiscal.invoices
         WHERE id = $1 AND company_id = $2 AND direction = 'received' AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(invoice.id())
    .bind(invoice.company_id())
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Err(conflict(TABLE));
    }
    Ok(sqlx::query_scalar(
        "SELECT operation_id FROM fiscal.invoice_operations WHERE invoice_id = $1",
    )
    .bind(invoice.id())
    .fetch_optional(&mut *conn)
    .await?)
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

/// A removed note keeps the link to its purchase, also one made after the note was read.
async fn leave_only_the_purchase(
    conn: &mut PgConnection,
    invoice_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "DELETE FROM fiscal.invoice_operations
         WHERE invoice_id = $1 AND operation <> 'purchase'",
    )
    .bind(invoice_id)
    .execute(&mut *conn)
    .await?;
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

async fn check_rule_revision(
    conn: &mut PgConnection,
    invoice: &Invoice,
) -> Result<(), RepositoryError> {
    let Some(issue) = invoice.issue() else {
        return Err(RepositoryError::Unexpected(
            "an issued note always has its issue data".into(),
        ));
    };
    let Some(expected) = invoice.rule_revision() else {
        return Err(RepositoryError::Unexpected(
            "an issued note is saved with the revision of the rule it read".into(),
        ));
    };
    let revision: Option<i64> = sqlx::query_scalar(
        "SELECT revision FROM fiscal.tax_rules WHERE id = $1 AND company_id = $2 FOR SHARE",
    )
    .bind(issue.tax_rule_id)
    .bind(invoice.company_id())
    .fetch_optional(&mut *conn)
    .await?;
    if revision != Some(expected) {
        return Err(conflict(RULE_CHANGED_CONFLICT));
    }
    Ok(())
}

async fn number_is_free(conn: &mut PgConnection, invoice: &Invoice) -> Result<(), RepositoryError> {
    match invoice.number_range() {
        Some(range) if voiding_writes::is_live(conn, invoice.company_id(), &range).await? => {
            Err(conflict(TABLE))
        }
        _ => Ok(()),
    }
}

async fn write_issue(conn: &mut PgConnection, invoice: &Invoice) -> Result<(), RepositoryError> {
    let Some(issue) = invoice.issue() else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO fiscal.issued_invoices
           (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
            additional_info, unanswered_cancel_reason, unanswered_cancel_sent_at,
            unanswered_cancel_failed_queries, unanswered_cancel_queried_at,
            tax_rule_version_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
         ON CONFLICT (invoice_id) DO UPDATE SET
           status = EXCLUDED.status, environment = EXCLUDED.environment,
           tax_rule_id = EXCLUDED.tax_rule_id, tax_rule_version_id = EXCLUDED.tax_rule_version_id,
           processing_since = EXCLUDED.processing_since,
           additional_info = EXCLUDED.additional_info,
           unanswered_cancel_reason = EXCLUDED.unanswered_cancel_reason,
           unanswered_cancel_sent_at = EXCLUDED.unanswered_cancel_sent_at,
           unanswered_cancel_failed_queries = EXCLUDED.unanswered_cancel_failed_queries,
           unanswered_cancel_queried_at = EXCLUDED.unanswered_cancel_queried_at",
    )
    .bind(invoice.id())
    .bind(sale_of(invoice)?)
    .bind(issue.status.as_str())
    .bind(issue.environment.as_str())
    .bind(issue.tax_rule_id)
    .bind(issue.processing_since)
    .bind(issue.additional_info.as_deref())
    .bind(
        issue
            .unanswered_cancellation
            .as_ref()
            .map(|mark| mark.reason.as_str()),
    )
    .bind(
        issue
            .unanswered_cancellation
            .as_ref()
            .map(|mark| mark.sent_at),
    )
    .bind(
        issue
            .unanswered_cancellation
            .as_ref()
            .map_or(0, |mark| mark.failed_queries),
    )
    .bind(
        issue
            .unanswered_cancellation
            .as_ref()
            .and_then(|mark| mark.queried_at),
    )
    .bind(issue.tax_rule_version_id)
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
    if !issue.vehicles.is_empty() {
        let positions: Vec<i16> = (0..issue.vehicles.len())
            .map(|position| i16::try_from(position).unwrap_or(i16::MAX))
            .collect();
        let roles: Vec<&str> = issue
            .vehicles
            .iter()
            .map(|vehicle| vehicle.role.as_str())
            .collect();
        let plates: Vec<&str> = issue
            .vehicles
            .iter()
            .map(|vehicle| vehicle.plate.as_str())
            .collect();
        let keys: Vec<String> = issue
            .vehicles
            .iter()
            .map(|vehicle| plate_key(&vehicle.plate))
            .collect();
        let ufs: Vec<&str> = issue
            .vehicles
            .iter()
            .map(|vehicle| vehicle.uf.as_str())
            .collect();
        sqlx::query(
            "INSERT INTO fiscal.invoice_vehicles (invoice_id, position, role, plate, plate_key, uf)
             SELECT $1, * FROM UNNEST($2::smallint[], $3::text[], $4::text[], $5::text[],
                                      $6::text[])
             ON CONFLICT (invoice_id, position) DO NOTHING",
        )
        .bind(invoice.id())
        .bind(&positions)
        .bind(&roles)
        .bind(&plates)
        .bind(&keys)
        .bind(&ufs)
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
        let (listed, counted) = if filter.with_removed {
            (list_invoices!(""), count_invoices!(""))
        } else {
            (
                list_invoices!(" AND i.deleted_at IS NULL"),
                count_invoices!(" AND i.deleted_at IS NULL"),
            )
        };
        let rows = sqlx::query_as::<_, InvoiceRow>(listed)
            .bind(company_id)
            .bind(direction)
            .bind(kind)
            .bind(status)
            .bind(operation)
            .bind(filter.operation_id)
            .bind(filter.document.as_deref())
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.ticket_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let items = self.assemble(rows).await?;
        let total: i64 = sqlx::query_scalar(counted)
            .bind(company_id)
            .bind(direction)
            .bind(kind)
            .bind(status)
            .bind(operation)
            .bind(filter.operation_id)
            .bind(filter.document.as_deref())
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.ticket_id)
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

    async fn unanswered_cancellations(
        &self,
        company_id: Uuid,
        sent_before: DateTime<Utc>,
    ) -> Result<Vec<Invoice>, RepositoryError> {
        let rows = sqlx::query_as::<_, InvoiceRow>(concat!(
            select_invoices!(),
            " WHERE i.company_id = $1 AND s.status = 'authorized'
                AND s.unanswered_cancel_sent_at < $2
                AND s.unanswered_cancel_reason IS NOT NULL
              ORDER BY s.unanswered_cancel_sent_at, i.id"
        ))
        .bind(company_id)
        .bind(sent_before)
        .fetch_all(&self.pool)
        .await?;
        self.assemble(rows).await
    }

    async fn late_remarks(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, RepositoryError> {
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, late_remark FROM fiscal.invoices
             WHERE company_id = $1 AND id = ANY($2) AND late_remark IS NOT NULL",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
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

    async fn duplicatas(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Vec<Duplicata>, RepositoryError> {
        let rows = sqlx::query_as::<_, (i16, Option<String>, NaiveDate, i64)>(
            "SELECT position, number, due_on, amount FROM fiscal.invoice_duplicatas
             WHERE invoice_id = $1 AND company_id = $2 ORDER BY position",
        )
        .bind(invoice_id)
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(position, number, due_on, amount)| Duplicata {
                position: position.unsigned_abs(),
                number,
                due_on,
                amount,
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

    async fn unlinked(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<Uuid>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_scalar(
            "SELECT i.id FROM fiscal.invoices i
             WHERE i.company_id = $1 AND i.id = ANY($2) AND i.deleted_at IS NULL
               AND NOT EXISTS (
                     SELECT 1 FROM fiscal.invoice_operations o WHERE o.invoice_id = i.id)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn corrections(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Vec<InvoiceCorrection>, RepositoryError> {
        correction_writes::of_note(&self.pool, company_id, invoice_id).await
    }

    async fn sending_corrections(
        &self,
        company_id: Uuid,
        sent_before: DateTime<Utc>,
    ) -> Result<Vec<InvoiceCorrection>, RepositoryError> {
        correction_writes::sending(&self.pool, company_id, sent_before).await
    }

    async fn correction_xml(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        sequence: i16,
    ) -> Result<Option<Vec<u8>>, RepositoryError> {
        correction_writes::event_xml(&self.pool, company_id, invoice_id, sequence).await
    }

    async fn register_correction(
        &self,
        correction: &InvoiceCorrection,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        correction_writes::register(&self.pool, correction, action).await
    }

    async fn save_correction(
        &self,
        correction: &InvoiceCorrection,
        event_xml: Option<&str>,
        action: Option<&ActionPerformed>,
    ) -> Result<(), RepositoryError> {
        correction_writes::save(&self.pool, correction, event_xml, action).await
    }

    async fn rejected_in_range(
        &self,
        company_id: Uuid,
        range: &NumberRange,
    ) -> Result<Vec<Invoice>, RepositoryError> {
        let rows = sqlx::query_as::<_, InvoiceRow>(concat!(
            select_invoices!(),
            " WHERE i.company_id = $1 AND i.direction = 'issued' AND i.environment = $2
                AND i.series = $3::integer::text AND s.status = 'rejected'
                AND CASE WHEN i.direction = 'issued' THEN i.number::bigint END BETWEEN $4 AND $5
              ORDER BY i.number::bigint"
        ))
        .bind(company_id)
        .bind(range.environment.as_str())
        .bind(range.series)
        .bind(range.first)
        .bind(range.last)
        .fetch_all(&self.pool)
        .await?;
        self.assemble(rows).await
    }

    async fn number_in_use(
        &self,
        company_id: Uuid,
        range: &NumberRange,
    ) -> Result<Option<(i64, IssueStatus)>, RepositoryError> {
        voiding_writes::number_in_use(&self.pool, company_id, range).await
    }

    async fn overlapping_voiding(
        &self,
        company_id: Uuid,
        range: &NumberRange,
    ) -> Result<Option<NumberVoiding>, RepositoryError> {
        voiding_writes::overlapping(&self.pool, company_id, range).await
    }

    async fn voidings(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<NumberVoiding>, RepositoryError> {
        voiding_writes::list(&self.pool, company_id, page).await
    }

    async fn find_voiding(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<NumberVoiding>, RepositoryError> {
        voiding_writes::find(&self.pool, company_id, id).await
    }

    async fn sending_voidings(
        &self,
        company_id: Uuid,
        sent_before: DateTime<Utc>,
    ) -> Result<Vec<NumberVoiding>, RepositoryError> {
        voiding_writes::sending(&self.pool, company_id, sent_before).await
    }

    async fn voiding_xml(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Vec<u8>>, RepositoryError> {
        voiding_writes::xml(&self.pool, company_id, id).await
    }

    async fn register_voiding(
        &self,
        voiding: &NumberVoiding,
        state: &str,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        voiding_writes::register(&self.pool, voiding, state, action).await
    }

    async fn save_voiding(
        &self,
        voiding: &NumberVoiding,
        xml: Option<&str>,
        action: Option<&ActionPerformed>,
        voided: &[(Invoice, ActionPerformed)],
    ) -> Result<(), RepositoryError> {
        voiding_writes::save(&self.pool, voiding, xml, action, voided).await
    }

    async fn last_vehicle_ufs(
        &self,
        company_id: Uuid,
        plate_keys: &[String],
    ) -> Result<HashMap<String, VehicleUf>, RepositoryError> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT DISTINCT ON (v.plate_key) v.plate_key, v.uf
             FROM fiscal.invoice_vehicles v
             JOIN fiscal.invoices i ON i.id = v.invoice_id
             JOIN fiscal.issued_invoices s ON s.invoice_id = v.invoice_id
             WHERE i.company_id = $1 AND i.deleted_at IS NULL AND v.plate_key = ANY($2)
               AND s.status IN ('authorized', 'canceled')
             ORDER BY v.plate_key, i.created_at DESC, i.id DESC, v.position",
        )
        .bind(company_id)
        .bind(plate_keys)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(key, uf)| Ok((key.clone(), VehicleUf::new(&key, &uf).map_err(corrupt)?)))
            .collect()
    }

    async fn has_issued(
        &self,
        company_id: Uuid,
        environment: NfeEnvironment,
        series: i32,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM fiscal.invoices i
               JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
               WHERE i.company_id = $1 AND s.environment = $2 AND i.series = $3::text)",
        )
        .bind(company_id)
        .bind(environment.as_str())
        .bind(series)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn highest_issued_number(
        &self,
        company_id: Uuid,
        environment: NfeEnvironment,
        series: i32,
    ) -> Result<Option<i64>, RepositoryError> {
        Ok(sqlx::query_scalar(HIGHEST_ISSUED_NUMBER)
            .bind(company_id)
            .bind(environment.as_str())
            .bind(series)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn next_free_number(
        &self,
        company_id: Uuid,
        environment: NfeEnvironment,
        series: i32,
        number: i64,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(NEXT_FREE_NUMBER)
            .bind(company_id)
            .bind(environment.as_str())
            .bind(series)
            .bind(number)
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

    async fn check_month(&self, company_id: Uuid, invoice_id: Uuid) -> Result<(), RepositoryError> {
        let Some(closed_months) = &self.closed_months else {
            return Ok(());
        };
        let month: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT date_trunc('month', coalesce(recorded_month, issued_on))::date
             FROM fiscal.invoices
             WHERE id = $1 AND company_id = $2 AND direction = 'received'",
        )
        .bind(invoice_id)
        .bind(company_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(month) = month else {
            return Ok(());
        };
        if closed_months
            .closed(company_id, &[month])
            .await?
            .contains(&month)
        {
            return Err(month_closed(month));
        }
        Ok(())
    }

    async fn saved_by(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
    }

    async fn register_received(
        &self,
        invoice: &Invoice,
        files: &[NewFile],
        action: &ActionPerformed,
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(attempt) = attempt {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, invoice.id()).await?;
        }
        insert_invoice(&mut tx, invoice).await?;
        mark_late(
            &mut tx,
            self.closed_months.as_deref(),
            invoice.company_id(),
            invoice.id(),
            invoice.issued_on(),
        )
        .await?;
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
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        check_rule_revision(&mut tx, invoice).await?;
        let (statement, counter) = match invoice.issue().map(|issue| issue.environment) {
            Some(NfeEnvironment::Production) => (
                concat!(
                    "UPDATE fiscal.profiles p SET next_production_number = $2 + 1
                     WHERE p.company_id = $1 AND p.series::text = $3 AND $2 = ",
                    next_free_number!("p.next_production_number", "'production'")
                ),
                "fiscal.profiles.next_production_number",
            ),
            Some(NfeEnvironment::Homologation) => (
                concat!(
                    "UPDATE fiscal.profiles p SET next_number = $2 + 1
                     WHERE p.company_id = $1 AND p.series::text = $3 AND $2 = ",
                    next_free_number!("p.next_number", "'homologation'")
                ),
                "fiscal.profiles.next_number",
            ),
            None => {
                return Err(RepositoryError::Unexpected(
                    "an issued note always has its issue data".into(),
                ));
            }
        };
        lock_counters(&mut tx, invoice.company_id()).await?;
        let taken = sqlx::query(statement)
            .bind(invoice.company_id())
            .bind(number)
            .bind(invoice.series())
            .execute(&mut *tx)
            .await?;
        if taken.rows_affected() != 1 {
            return Err(conflict(counter));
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
        .fetch_one(&mut *tx)
        .await?;
        if invoiced {
            return Err(conflict(ACTIVE_SALE_CONFLICT));
        }
        insert_invoice(&mut tx, invoice).await?;
        write_issue(&mut tx, invoice).await?;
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

    async fn save(
        &self,
        invoice: &Invoice,
        previous: Option<IssueStatus>,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.store(invoice, previous, None, None, files, action)
            .await
    }

    async fn save_unsent(
        &self,
        read: &Invoice,
        invoice: &Invoice,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.store(invoice, read.status(), None, Some(read), files, action)
            .await
    }

    async fn save_with_mark(
        &self,
        invoice: &Invoice,
        previous: Option<IssueStatus>,
        marked_at: Option<DateTime<Utc>>,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.store(invoice, previous, Some(marked_at), None, files, action)
            .await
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
        claim: Option<(&Attempt, Uuid)>,
    ) -> Result<NoteOutcome, UseCaseError> {
        let Some(first) = actions.first() else {
            return Err(RepositoryError::Unexpected("a restore needs its audit".into()).into());
        };
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        if let Some((attempt, invoice_id)) = claim {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, invoice_id).await?;
        }
        let applied = apply(
            &mut tx,
            &caller_of(first),
            company_id,
            write,
            Some(guard),
            self.closed_months.as_deref(),
        )
        .await?;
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

    async fn save_received(
        &self,
        invoice: &Invoice,
        typed: bool,
        guard: Option<&dyn TitleGuard>,
        expected: Option<Option<Uuid>>,
        action: &ActionPerformed,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        refuse_closed(
            &mut tx,
            self.closed_months.as_deref(),
            invoice.company_id(),
            invoice.id(),
            typed.then(|| invoice.issued_on()),
        )
        .await?;
        lock_title_link(&mut tx, invoice.id()).await?;
        if let Some(guard) = guard {
            let tied = ticket_writes::of_note(&mut *tx, invoice.company_id(), invoice.id()).await?;
            if let Some(ticket) = &tied {
                ticket_writes::hold_ticket(&mut tx, ticket.id).await?;
            }
            guard
                .check_link(invoice.id(), invoice.operation(), tied.as_ref())
                .await?;
        }
        check_expected_link(expected, locked_link(&mut tx, invoice).await?)?;
        if typed {
            retype(
                &mut tx,
                invoice.company_id(),
                invoice.id(),
                &invoice.received_data(),
            )
            .await?;
        }
        if guard.is_some() {
            write_operation(&mut tx, invoice).await?;
        }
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

    async fn link_purchase(
        &self,
        invoice: &Invoice,
        previous: Option<Uuid>,
        entry: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await.map_err(RepositoryError::from)?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        lock_title_link(&mut tx, invoice.id()).await?;
        check_expected_link(Some(previous), locked_link(&mut tx, invoice).await?)?;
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
        Ok(true)
    }

    async fn ticket(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteTicket>, RepositoryError> {
        ticket_writes::of_note(&self.pool, company_id, invoice_id).await
    }

    async fn save_ticket(
        &self,
        invoice: &Invoice,
        previous: Option<Uuid>,
        ticket: Option<&NoteTicket>,
        guard: Option<&dyn TitleGuard>,
        action: &ActionPerformed,
    ) -> Result<(), UseCaseError> {
        ticket_writes::save(
            &self.pool,
            self.closed_months.as_deref(),
            invoice,
            previous,
            ticket,
            guard,
            action,
        )
        .await
    }

    async fn purge(
        &self,
        invoice: &Invoice,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        refuse_closed(
            &mut tx,
            self.closed_months.as_deref(),
            invoice.company_id(),
            invoice.id(),
            None,
        )
        .await?;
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
    use chrono::{Datelike, TimeDelta};

    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
    use crate::application::repositories::traits::fiscal_profile_repository::{
        COUNTER_LOCKED_CONFLICT, CounterChanges, FiscalProfileRepository,
    };
    use crate::application::repositories::traits::import_repository::{NoteWrite, TitleGuard};
    use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
    use crate::application::usecases::fixtures::{
        COMPANY_CNPJ, FARMER_CPF, access_key, date, document, inbox, owner, purchase,
        ready_profile, received, received_data, tax_profile, tax_rule,
    };
    use crate::application::usecases::invoice::update::FinanceTitleGuard;
    use crate::enterprise::entities::fiscal_profile::{
        FiscalProfile, FiscalProfileRecord, ProfileData,
    };
    use crate::enterprise::entities::invoice::IssuedDraft;
    use crate::enterprise::value_objects::destination::Destination;
    use crate::infra::database::customer_tax_profile_repository::PgCustomerTaxProfileRepository;
    use crate::infra::database::fiscal_profile_repository::PgFiscalProfileRepository;
    use crate::infra::database::note_writes::link;
    use crate::infra::database::tax_rule_repository::PgTaxRuleRepository;
    use crate::infra::database::testing::{action, migrate, outbox_types};

    struct Setup {
        company_id: Uuid,
        rule_id: Uuid,
        repository: PgInvoiceRepository,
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
        .with_rule_version(setup.rule_id, 0)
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

    struct NoTitle;

    #[async_trait]
    impl TitleGuard for NoTitle {
        async fn check_link(
            &self,
            _: Uuid,
            _: Option<InvoiceOperation>,
            _: Option<&NoteTicket>,
        ) -> Result<(), UseCaseError> {
            Ok(())
        }

        async fn check_tie(&self, _: Uuid, _: Uuid, _: Option<Uuid>) -> Result<(), UseCaseError> {
            Ok(())
        }
    }

    /// A note of 2026-10-01 registered while its month was open, and a repository that then
    /// sees `month` closed.
    async fn note_and_closed_repository(
        pool: &PgPool,
        month: &str,
    ) -> (Invoice, PgInvoiceRepository) {
        use crate::application::ports::fakes::closed_months::FakeClosedMonths;

        migrate(pool).await;
        let invoice = received(Uuid::now_v7(), None);
        PgInvoiceRepository::new(pool.clone())
            .register_received(&invoice, &[], &action(invoice.id()), None)
            .await
            .unwrap();
        let closed = FakeClosedMonths([date(month)].into());
        (
            invoice,
            PgInvoiceRepository::new(pool.clone()).with_closed_months(Arc::new(closed)),
        )
    }

    fn is_closed(result: Result<(), RepositoryError>) -> bool {
        matches!(result, Err(RepositoryError::PeriodClosed { .. }))
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_of_a_closed_month_is_not_updated(pool: PgPool) {
        let (invoice, repository) = note_and_closed_repository(&pool, "2026-10-01").await;

        for typed in [true, false] {
            let saved = repository
                .save_received(&invoice, typed, None, None, &action(invoice.id()))
                .await;

            assert!(
                matches!(saved, Err(UseCaseError::PeriodClosed { .. })),
                "typed {typed}"
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_of_a_closed_month_is_not_removed(pool: PgPool) {
        let (mut invoice, repository) = note_and_closed_repository(&pool, "2026-10-01").await;
        invoice.remove().unwrap();

        let saved = repository
            .save(&invoice, None, &[], &action(invoice.id()))
            .await;

        assert!(is_closed(saved));
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_is_not_moved_into_a_closed_month(pool: PgPool) {
        let (mut invoice, repository) = note_and_closed_repository(&pool, "2026-09-01").await;
        let mut data = received_data(1);
        data.issued_on = date("2026-09-15");
        invoice.retype(data).unwrap();

        let saved = repository
            .save_received(&invoice, true, None, None, &action(invoice.id()))
            .await;

        assert!(matches!(saved, Err(UseCaseError::PeriodClosed { .. })));
    }

    /// Refuses only when asked under the lock that whoever makes a bill or a purchase takes.
    struct AskedUnderTheLock(PgPool);

    #[async_trait]
    impl TitleGuard for AskedUnderTheLock {
        async fn check_link(
            &self,
            invoice_id: Uuid,
            _: Option<InvoiceOperation>,
            _: Option<&NoteTicket>,
        ) -> Result<(), UseCaseError> {
            let free: bool = sqlx::query_scalar(
                "SELECT pg_try_advisory_xact_lock(hashtextextended('nfe-title:' || $1::text, 0))",
            )
            .bind(invoice_id)
            .fetch_one(&self.0)
            .await
            .unwrap();
            if free {
                Ok(())
            } else {
                Err(UseCaseError::Forbidden("asked under the lock"))
            }
        }

        async fn check_tie(
            &self,
            invoice_id: Uuid,
            _: Uuid,
            _: Option<Uuid>,
        ) -> Result<(), UseCaseError> {
            self.check_link(invoice_id, None, None).await
        }
    }

    async fn registered(pool: &PgPool) -> (Invoice, PgInvoiceRepository) {
        migrate(pool).await;
        let invoice = received(Uuid::now_v7(), None);
        let repository = PgInvoiceRepository::new(pool.clone());
        repository
            .register_received(&invoice, &[], &action(invoice.id()), None)
            .await
            .unwrap();
        (invoice, repository)
    }

    fn linked_to_a_purchase(invoice: &Invoice) -> Invoice {
        let mut invoice = invoice.clone();
        invoice
            .link(Some(InvoiceOperation::Purchase(Uuid::now_v7())))
            .unwrap();
        invoice
    }

    #[sqlx::test(migrations = false)]
    async fn a_link_and_the_end_of_one_ask_the_guard_under_the_notes_lock(pool: PgPool) {
        let (unlinked, repository) = registered(&pool).await;
        let linked = linked_to_a_purchase(&unlinked);
        let guard = AskedUnderTheLock(pool.clone());

        for (note, typed) in [(&linked, true), (&linked, false), (&unlinked, false)] {
            let saved = repository
                .save_received(note, typed, Some(&guard), None, &action(note.id()))
                .await;

            assert!(
                matches!(saved, Err(UseCaseError::Forbidden("asked under the lock"))),
                "{:?} typed {typed}",
                note.operation()
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_link_arrives_once_even_with_its_month_closed(pool: PgPool) {
        let (read, repository) = note_and_closed_repository(&pool, "2026-10-01").await;
        let note = linked_to_a_purchase(&read);
        let entry = inbox("fiscal.PurchaseRegistered");

        for first in [true, false] {
            let linked = repository
                .link_purchase(&note, None, &entry, &action(note.id()))
                .await
                .unwrap();
            assert_eq!(linked, first);
        }
        let stored = repository
            .find_by_id(note.company_id(), note.id())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(stored.operation(), note.operation());
        assert_eq!(
            outbox_types(&pool).await,
            [
                "ActionPerformed",
                "ActionPerformed",
                "FiscalNoteChanged",
                "FiscalNoteChanged"
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_linked_or_removed_meanwhile_is_a_conflict_and_its_message_comes_again(
        pool: PgPool,
    ) {
        let (read, repository) = registered(&pool).await;
        let note = linked_to_a_purchase(&read);
        let action = action(note.id());
        let entry = inbox("fiscal.PurchaseRegistered");

        let another_link = repository
            .link_purchase(&note, Some(Uuid::now_v7()), &entry, &action)
            .await;
        let again = repository.link_purchase(&note, None, &entry, &action).await;
        let mut removed = note.clone();
        removed.remove().unwrap();
        repository.save(&removed, None, &[], &action).await.unwrap();
        let after_the_removal = repository
            .link_purchase(&note, None, &inbox("fiscal.PurchaseRegistered"), &action)
            .await;

        assert!(matches!(another_link, Err(UseCaseError::Conflict { .. })));
        assert!(again.unwrap());
        assert!(matches!(
            after_the_removal,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn two_people_linking_a_note_at_once_keep_the_first(pool: PgPool) {
        let (invoice, repository) = registered(&pool).await;
        let [one, other] = [(); 2].map(|()| linked_to_a_purchase(&invoice));
        let action = action(invoice.id());

        let (first, second) = tokio::join!(
            repository.save_received(&one, false, Some(&NoTitle), Some(None), &action),
            repository.save_received(&other, false, Some(&NoTitle), Some(None), &action),
        );
        let stored = repository
            .find_by_id(invoice.company_id(), invoice.id())
            .await
            .unwrap()
            .unwrap();

        let (winner, refused) = match (first, second) {
            (Ok(()), Err(refused)) => (one, refused),
            (Err(refused), Ok(())) => (other, refused),
            both => panic!("{both:?}"),
        };
        assert_eq!(stored.operation(), winner.operation());
        assert!(
            matches!(
                refused,
                UseCaseError::Conflict {
                    code: "conflict",
                    ..
                }
            ),
            "{refused:?}"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_data_of_a_note_changes_only_when_typed(pool: PgPool) {
        let (invoice, repository) = registered(&pool).await;
        let mut changed = linked_to_a_purchase(&invoice);
        let mut data = received_data(1);
        data.number = "90".to_string();
        changed.retype(data).unwrap();

        for (typed, number) in [(false, "123"), (true, "90")] {
            repository
                .save_received(&changed, typed, Some(&NoTitle), None, &action(invoice.id()))
                .await
                .unwrap();
            let stored = repository
                .find_by_id(invoice.company_id(), invoice.id())
                .await
                .unwrap()
                .unwrap();

            assert_eq!(stored.number(), number);
            assert_eq!(stored.operation(), changed.operation());
        }
    }

    #[sqlx::test(migrations = false)]
    async fn typing_a_number_keeps_the_link_somebody_made_meanwhile(pool: PgPool) {
        let (read, repository) = registered(&pool).await;
        let linked = linked_to_a_purchase(&read);
        repository
            .save_received(&linked, false, Some(&NoTitle), None, &action(read.id()))
            .await
            .unwrap();
        let mut typed = read.clone();
        let mut data = received_data(1);
        data.number = "90".to_string();
        typed.retype(data).unwrap();

        repository
            .save_received(&typed, true, None, None, &action(read.id()))
            .await
            .unwrap();
        let stored = repository
            .find_by_id(read.company_id(), read.id())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(stored.number(), "90");
        assert_eq!(stored.operation(), linked.operation());
    }

    async fn until_a_lock_is_waited_for(pool: &PgPool) {
        for _ in 0..2_000 {
            let blocked: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if blocked > 0 {
                break;
            }
            tokio::task::yield_now().await;
        }
    }

    /// The order of `save_received`: in the other one, an import and an edit of the same note would
    /// wait for each other.
    #[sqlx::test(migrations = false)]
    async fn an_import_that_waits_for_a_bill_does_not_hold_the_note(pool: PgPool) {
        let (invoice, repository) = registered(&pool).await;
        let write = NoteWrite::Change {
            invoice_id: invoice.id(),
            restore: false,
            xml: None,
            details: None,
            pdf: None,
            link: Some(InvoiceOperation::Purchase(Uuid::now_v7())),
        };
        let mut bill = pool.begin().await.unwrap();
        lock_title_link(&mut bill, invoice.id()).await.unwrap();
        let waiting = tokio::spawn(async move {
            repository
                .restore_received(
                    invoice.company_id(),
                    &write,
                    &NoTitle,
                    &[action(invoice.id())],
                    None,
                )
                .await
        });
        until_a_lock_is_waited_for(&pool).await;

        let free = sqlx::query("SELECT id FROM fiscal.invoices FOR UPDATE NOWAIT")
            .fetch_all(&mut *bill)
            .await;
        bill.rollback().await.unwrap();
        let written = waiting.await.unwrap();

        assert_eq!(free.unwrap().len(), 1);
        assert!(matches!(written, Ok(NoteOutcome::Written { .. })));
    }

    #[sqlx::test(migrations = false)]
    async fn a_removal_waits_for_the_purchase_being_made_from_the_note(pool: PgPool) {
        let (read, repository) = registered(&pool).await;
        let mut removed = read.clone();
        removed.remove().unwrap();
        let mut purchase = pool.begin().await.unwrap();
        lock_title_link(&mut purchase, read.id()).await.unwrap();
        let waiting = tokio::spawn({
            let repository = PgInvoiceRepository::new(pool.clone());
            async move {
                repository
                    .save(&removed, None, &[], &action(removed.id()))
                    .await
            }
        });
        until_a_lock_is_waited_for(&pool).await;

        let active = sqlx::query(
            "SELECT id FROM fiscal.invoices WHERE deleted_at IS NULL FOR UPDATE NOWAIT",
        )
        .fetch_all(&mut *purchase)
        .await;
        purchase.rollback().await.unwrap();
        waiting.await.unwrap().unwrap();
        let found = repository
            .find_by_id(read.company_id(), read.id())
            .await
            .unwrap();

        assert_eq!(active.unwrap().len(), 1);
        assert!(found.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn an_edit_does_not_bring_back_a_note_removed_meanwhile(pool: PgPool) {
        let (read, repository) = registered(&pool).await;
        let mut removed = read.clone();
        removed.remove().unwrap();
        repository
            .save(&removed, None, &[], &action(read.id()))
            .await
            .unwrap();

        let edited = repository
            .save_received(&read, true, None, None, &action(read.id()))
            .await;
        let found = repository
            .find_by_id(read.company_id(), read.id())
            .await
            .unwrap();

        assert!(matches!(
            edited,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(found.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn a_removal_keeps_only_a_purchase_linked_after_the_note_was_read(pool: PgPool) {
        let (read, repository) = registered(&pool).await;
        let mut removed = read.clone();
        removed.remove().unwrap();
        let purchase = InvoiceOperation::Purchase(Uuid::now_v7());

        for (meanwhile, kept) in [
            (InvoiceOperation::Freight(Uuid::now_v7()), None),
            (purchase, Some(purchase)),
        ] {
            let mut conn = pool.acquire().await.unwrap();
            link(&mut conn, read.id(), Some(meanwhile)).await.unwrap();
            drop(conn);
            repository
                .save(&removed, None, &[], &action(read.id()))
                .await
                .unwrap();
            let stored = repository
                .find_any(read.company_id(), read.id())
                .await
                .unwrap()
                .unwrap();

            assert_eq!(stored.operation(), kept, "{meanwhile:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_restored_note_has_only_the_link_it_was_restored_with(pool: PgPool) {
        let (read, repository) = registered(&pool).await;
        let mut removed = read.clone();
        removed.remove().unwrap();
        let [old, new] = [(); 2].map(|()| InvoiceOperation::Purchase(Uuid::now_v7()));

        for with in [None, Some(new)] {
            let mut conn = pool.acquire().await.unwrap();
            link(&mut conn, read.id(), Some(old)).await.unwrap();
            drop(conn);
            repository
                .save(&removed, None, &[], &action(read.id()))
                .await
                .unwrap();
            let restore = NoteWrite::Change {
                invoice_id: read.id(),
                restore: true,
                xml: None,
                details: None,
                pdf: None,
                link: with,
            };
            repository
                .restore_received(
                    read.company_id(),
                    &restore,
                    &NoTitle,
                    &[action(read.id())],
                    None,
                )
                .await
                .unwrap();
            let restored = repository
                .find_by_id(read.company_id(), read.id())
                .await
                .unwrap()
                .unwrap();

            assert_eq!(restored.operation(), with);
        }
    }

    /// The received notes 4820 and 4821 of one company.
    async fn two_notes(pool: &PgPool) -> ([Invoice; 2], PgInvoiceRepository) {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let repository = PgInvoiceRepository::new(pool.clone());
        let notes = [(1, "4820"), (2, "4821")].map(|(seed, number)| {
            let mut data = received_data(seed);
            data.number = number.to_string();
            Invoice::received(company_id, data, None).unwrap()
        });
        for note in &notes {
            repository
                .register_received(note, &[], &action(note.id()), None)
                .await
                .unwrap();
        }
        (notes, repository)
    }

    fn scale_ticket(code: &str) -> NoteTicket {
        NoteTicket {
            id: Uuid::now_v7(),
            code: code.to_string(),
        }
    }

    fn is_of_the_note_4820(tied: &Result<(), UseCaseError>) -> bool {
        matches!(
            tied,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "ticket_has_invoice",
                message,
            })) if message == "Este ticket já está ligado à nota 4820."
        )
    }

    #[sqlx::test(migrations = false)]
    async fn two_notes_tied_to_the_same_ticket_at_once_keep_the_first(pool: PgPool) {
        let ([one, other], repository) = two_notes(&pool).await;
        let ticket = scale_ticket("48213");
        let mut first = pool.begin().await.unwrap();
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('invoice-ticket:' || $1::text, 0))",
        )
        .bind(ticket.id)
        .execute(&mut *first)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.invoice_tickets
               (invoice_id, ticket_id, company_id, ticket_code, created_at)
             VALUES ($1, $2, $3, $4, now())",
        )
        .bind(one.id())
        .bind(ticket.id)
        .bind(one.company_id())
        .bind(&ticket.code)
        .execute(&mut *first)
        .await
        .unwrap();
        let waiting = tokio::spawn(async move {
            repository
                .save_ticket(&other, None, Some(&ticket), None, &action(other.id()))
                .await
        });
        until_a_lock_is_waited_for(&pool).await;
        first.commit().await.unwrap();

        let second = waiting.await.unwrap();

        assert!(is_of_the_note_4820(&second), "{second:?}");
    }

    #[sqlx::test(migrations = false)]
    async fn a_tie_asks_the_guard_under_the_notes_lock_and_an_untie_does_not(pool: PgPool) {
        let ([note, _], repository) = two_notes(&pool).await;
        let ticket = scale_ticket("48213");
        let guard = AskedUnderTheLock(pool.clone());

        let refused = repository
            .save_ticket(&note, None, Some(&ticket), Some(&guard), &action(note.id()))
            .await;
        repository
            .save_ticket(&note, None, Some(&ticket), None, &action(note.id()))
            .await
            .unwrap();
        let untied = repository
            .save_ticket(
                &note,
                Some(ticket.id),
                None,
                Some(&guard),
                &action(note.id()),
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Forbidden("asked under the lock"))
        ));
        assert!(untied.is_ok(), "{untied:?}");
    }

    /// Each is saved from a note read before the other was.
    #[sqlx::test(migrations = false)]
    async fn a_link_to_supplies_and_a_tie_each_find_the_other_already_saved(pool: PgPool) {
        let ([tied, linked], repository) = two_notes(&pool).await;
        let (company_id, supplies) = (tied.company_id(), Uuid::now_v7());
        let actor = owner(company_id);
        let guard = FinanceTitleGuard {
            finance: Arc::new(FakeFinanceDirectory::default().with_input_purchase(
                company_id,
                None,
                purchase(supplies, "registered", false),
            )),
            tickets: None,
            actor: &actor,
        };
        let to_supplies = |note: &Invoice| {
            let mut note = note.clone();
            note.link(Some(InvoiceOperation::InputPurchase(supplies)))
                .unwrap();
            note
        };
        let tie = |note: Invoice| {
            let (repository, guard) = (&repository, &guard);
            async move {
                let ticket = scale_ticket("48213");
                repository
                    .save_ticket(&note, None, Some(&ticket), Some(guard), &action(note.id()))
                    .await
            }
        };
        let link = |note: Invoice| {
            let (repository, guard) = (&repository, &guard);
            async move {
                repository
                    .save_received(&note, false, Some(guard), None, &action(note.id()))
                    .await
            }
        };

        tie(tied.clone()).await.unwrap();
        let second_link = link(to_supplies(&tied)).await;
        link(to_supplies(&linked)).await.unwrap();
        let second_tie = tie(linked).await;

        assert!(matches!(
            second_link,
            Err(UseCaseError::Detailed(refusal)) if refusal.code == "invoice_has_ticket"
        ));
        assert!(matches!(
            second_tie,
            Err(UseCaseError::Detailed(refusal)) if refusal.code == "invoice_has_purchase"
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_is_found_by_its_ticket_in_its_own_company(pool: PgPool) {
        let ([one, other], repository) = two_notes(&pool).await;
        let ticket = scale_ticket("48213");
        repository
            .save_ticket(&one, None, Some(&ticket), None, &action(one.id()))
            .await
            .unwrap();
        let filter = InvoiceFilter {
            ticket_id: Some(ticket.id),
            ..InvoiceFilter::default()
        };
        let page = PageRequest::new(None, None).unwrap();

        let found = repository
            .list(one.company_id(), &filter, &page)
            .await
            .unwrap();
        let elsewhere = repository
            .list(Uuid::now_v7(), &filter, &page)
            .await
            .unwrap();

        assert_eq!((found.total, elsewhere.total), (1, 0));
        assert_eq!(found.items[0].id(), one.id());
        for (company_id, note, tied) in [
            (one.company_id(), one.id(), Some(ticket)),
            (one.company_id(), other.id(), None),
            (Uuid::now_v7(), one.id(), None),
        ] {
            assert_eq!(repository.ticket(company_id, note).await.unwrap(), tied);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_ticket_changed_meanwhile_is_a_conflict(pool: PgPool) {
        let ([note, _], repository) = two_notes(&pool).await;
        let [first, second] = ["48213", "48214"].map(scale_ticket);
        repository
            .save_ticket(&note, None, Some(&first), None, &action(note.id()))
            .await
            .unwrap();

        let stale = repository
            .save_ticket(&note, None, Some(&second), None, &action(note.id()))
            .await;
        let kept = repository
            .ticket(note.company_id(), note.id())
            .await
            .unwrap();
        repository
            .save_ticket(&note, Some(first.id), None, None, &action(note.id()))
            .await
            .unwrap();

        assert!(matches!(
            stale,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert_eq!(kept, Some(first));
        assert_eq!(
            repository
                .ticket(note.company_id(), note.id())
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn removing_the_note_frees_the_ticket(pool: PgPool) {
        let ([mut one, other], repository) = two_notes(&pool).await;
        let ticket = scale_ticket("48213");
        repository
            .save_ticket(&one, None, Some(&ticket), None, &action(one.id()))
            .await
            .unwrap();

        let taken = repository
            .save_ticket(&other, None, Some(&ticket), None, &action(other.id()))
            .await;
        one.remove().unwrap();
        repository
            .save(&one, None, &[], &action(one.id()))
            .await
            .unwrap();
        repository
            .save_ticket(&other, None, Some(&ticket), None, &action(other.id()))
            .await
            .unwrap();

        assert!(is_of_the_note_4820(&taken), "{taken:?}");
        assert_eq!(
            repository.ticket(one.company_id(), one.id()).await.unwrap(),
            None
        );
    }

    /// The version before this one removes a note and leaves its row in `invoice_tickets`.
    #[sqlx::test(migrations = false)]
    async fn a_note_removed_by_the_version_before_holds_no_ticket(pool: PgPool) {
        let ([one, other], repository) = two_notes(&pool).await;
        let ticket = scale_ticket("48213");
        repository
            .save_ticket(&one, None, Some(&ticket), None, &action(one.id()))
            .await
            .unwrap();
        sqlx::query("UPDATE fiscal.invoices SET deleted_at = now() WHERE id = $1")
            .bind(one.id())
            .execute(&pool)
            .await
            .unwrap();
        let restore = NoteWrite::Change {
            invoice_id: one.id(),
            restore: true,
            xml: None,
            details: None,
            pdf: None,
            link: None,
        };

        repository
            .save_ticket(&other, None, Some(&ticket), None, &action(other.id()))
            .await
            .unwrap();
        let restored = repository
            .restore_received(
                one.company_id(),
                &restore,
                &NoTitle,
                &[action(one.id())],
                None,
            )
            .await;

        assert!(matches!(restored, Ok(NoteOutcome::Written { .. })));
        assert_eq!(
            repository.ticket(one.company_id(), one.id()).await.unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_closed_month_of_the_note_refuses_the_tie(pool: PgPool) {
        let (invoice, repository) = note_and_closed_repository(&pool, "2026-10-01").await;

        let tied = repository
            .save_ticket(
                &invoice,
                None,
                Some(&scale_ticket("48213")),
                None,
                &action(invoice.id()),
            )
            .await;

        assert!(matches!(tied, Err(UseCaseError::PeriodClosed { .. })));
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_of_a_closed_month_is_not_purged(pool: PgPool) {
        let (invoice, repository) = note_and_closed_repository(&pool, "2026-10-01").await;

        let purged = repository.purge(&invoice, &action(invoice.id())).await;

        assert!(is_closed(purged));
    }

    #[sqlx::test(migrations = false)]
    async fn nothing_is_attached_or_restored_on_a_note_of_a_closed_month(pool: PgPool) {
        let (invoice, repository) = note_and_closed_repository(&pool, "2026-10-01").await;
        let write = NoteWrite::Change {
            invoice_id: invoice.id(),
            restore: false,
            xml: None,
            details: None,
            pdf: None,
            link: None,
        };

        let outcome = repository
            .restore_received(
                invoice.company_id(),
                &write,
                &NoTitle,
                &[action(invoice.id())],
                None,
            )
            .await;

        assert!(matches!(outcome, Err(UseCaseError::PeriodClosed { .. })));
    }

    #[sqlx::test(migrations = false)]
    async fn check_month_refuses_a_closed_month_and_takes_a_late_note_by_the_one_it_came_in(
        pool: PgPool,
    ) {
        let (invoice, repository) = note_and_closed_repository(&pool, "2026-10-01").await;

        let closed = repository
            .check_month(invoice.company_id(), invoice.id())
            .await;
        sqlx::query(
            "UPDATE fiscal.invoices SET recorded_month = DATE '2026-11-01', late_remark = 'Nota de 10/2026 lançada depois do fechamento.'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let late = repository
            .check_month(invoice.company_id(), invoice.id())
            .await;

        assert!(is_closed(closed));
        assert!(late.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_of_a_closed_month_is_accepted_late(pool: PgPool) {
        use crate::application::ports::fakes::closed_months::FakeClosedMonths;

        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let invoice = received(company_id, None);
        let month = invoice.issued_on().with_day(1).unwrap();
        let repository = PgInvoiceRepository::new(pool.clone())
            .with_closed_months(Arc::new(FakeClosedMonths([month].into())));

        repository
            .register_received(&invoice, &[], &action(invoice.id()), None)
            .await
            .unwrap();
        let remarks = repository
            .late_remarks(company_id, &[invoice.id()])
            .await
            .unwrap();
        assert!(remarks[&invoice.id()].ends_with("lançada depois do fechamento."));
    }

    #[sqlx::test(migrations = false)]
    async fn a_late_note_is_locked_by_the_month_it_was_recorded_in(pool: PgPool) {
        use crate::application::ports::fakes::closed_months::FakeClosedMonths;

        migrate(&pool).await;
        let invoice = received(Uuid::now_v7(), None);
        let issued = date("2026-10-01");
        PgInvoiceRepository::new(pool.clone())
            .with_closed_months(Arc::new(FakeClosedMonths([issued].into())))
            .register_received(&invoice, &[], &action(invoice.id()), None)
            .await
            .unwrap();
        let recorded: NaiveDate =
            sqlx::query_scalar("SELECT recorded_month FROM fiscal.invoices WHERE id = $1")
                .bind(invoice.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        let mut tx = pool.begin().await.unwrap();

        for (closed, new_date, refused) in [
            (vec![issued], None, false),
            (vec![issued], Some(date("2026-10-20")), false),
            (
                vec![issued, date("2026-09-01")],
                Some(date("2026-09-15")),
                true,
            ),
            (vec![recorded], None, true),
        ] {
            let months = FakeClosedMonths(closed.into_iter().collect());

            let result = refuse_closed(
                &mut tx,
                Some(&months),
                invoice.company_id(),
                invoice.id(),
                new_date,
            )
            .await;

            assert_eq!(is_closed(result), refused, "{months:?} {new_date:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_save_that_waited_for_the_lock_of_another_save_sees_the_status_it_left(pool: PgPool) {
        let setup = setup(&pool).await;
        let mut invoice = issued(&setup, 1, Uuid::now_v7());
        setup
            .repository
            .register_issued(&invoice, 1, &action(invoice.id()))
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
            .retry(
                setup.rule_id,
                setup.rule_id,
                0,
                date("2026-10-16"),
                Utc::now(),
                None,
            )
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
        until_a_lock_is_waited_for(&pool).await;
        first.commit().await.unwrap();

        let result = waiting.await.unwrap();

        assert!(
            matches!(result, Err(RepositoryError::Conflict(_))),
            "the second save passed over a note another save had moved to processing: {result:?}"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_signed_since_it_was_read_is_never_rejected_as_unsent(pool: PgPool) {
        let setup = setup(&pool).await;
        let read = issued(&setup, 1, Uuid::now_v7());
        let action = action(read.id());
        setup
            .repository
            .register_issued(&read, 1, &action)
            .await
            .unwrap();
        let mut signed = read.clone();
        signed.sign(access_key(11)).unwrap();
        setup
            .repository
            .save_unsent(&read, &signed, &[], &action)
            .await
            .unwrap();
        let mut rejected = read.clone();
        rejected
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Rejected,
                "1412600",
            ))
            .unwrap();

        let refused = setup
            .repository
            .save_unsent(&read, &rejected, &[], &action)
            .await;

        assert!(
            matches!(refused, Err(RepositoryError::Conflict(_))),
            "{refused:?}"
        );
        let stored = setup
            .repository
            .find_by_id(setup.company_id, read.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Processing));
        assert_eq!(stored.access_key(), signed.access_key());
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_rejected_or_sent_anew_since_it_was_read_refuses_a_late_signature(pool: PgPool) {
        let setup = setup(&pool).await;
        let read = issued(&setup, 1, Uuid::now_v7());
        let action = action(read.id());
        setup
            .repository
            .register_issued(&read, 1, &action)
            .await
            .unwrap();
        let mut late = read.clone();
        late.sign(access_key(11)).unwrap();
        let mut current = read.clone();
        current
            .record_answer(answer(
                SefazStep::Transmission,
                IssueStatus::Rejected,
                "1412600",
            ))
            .unwrap();
        setup
            .repository
            .save_unsent(&read, &current, &[], &action)
            .await
            .unwrap();

        let after_the_rejection = setup
            .repository
            .save_unsent(&read, &late, &[], &action)
            .await;
        current
            .retry(
                setup.rule_id,
                setup.rule_id,
                0,
                date("2026-10-16"),
                Utc::now() + TimeDelta::minutes(5),
                None,
            )
            .unwrap();
        setup
            .repository
            .save(&current, Some(IssueStatus::Rejected), &[], &action)
            .await
            .unwrap();
        let after_the_retry = setup
            .repository
            .save_unsent(&read, &late, &[], &action)
            .await;

        for refused in [after_the_rejection, after_the_retry] {
            assert!(
                matches!(refused, Err(RepositoryError::Conflict(_))),
                "{refused:?}"
            );
        }
        let stored = setup
            .repository
            .find_by_id(setup.company_id, read.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Processing));
        assert_eq!(stored.access_key(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn an_issued_note_takes_its_number_once_and_keeps_its_answers_and_files(pool: PgPool) {
        let setup = setup(&pool).await;
        let sale_id = Uuid::now_v7();
        let mut invoice = issued(&setup, 1, sale_id);
        setup
            .repository
            .register_issued(&invoice, 1, &action(invoice.id()))
            .await
            .unwrap();
        let rival = issued(&setup, 1, sale_id);
        assert!(matches!(
            setup
                .repository
                .register_issued(&rival, 1, &action(rival.id()))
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
            Some(2)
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
        assert!(
            setup
                .repository
                .has_issued(setup.company_id, NfeEnvironment::Homologation, 1)
                .await
                .unwrap()
        );
    }

    async fn authorized(setup: &Setup, number: i64) -> Invoice {
        let mut invoice = issued(setup, number, Uuid::now_v7());
        setup
            .repository
            .register_issued(&invoice, number, &action(invoice.id()))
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
        invoice
    }

    async fn marked(setup: &Setup, number: i64, sent_at: DateTime<Utc>) -> Invoice {
        let mut invoice = authorized(setup, number).await;
        invoice
            .mark_cancellation_unanswered("Venda desfeita pelo comprador", sent_at)
            .unwrap();
        setup
            .repository
            .save_with_mark(
                &invoice,
                Some(IssueStatus::Authorized),
                None,
                &[],
                &action(invoice.id()),
            )
            .await
            .unwrap();
        invoice
    }

    #[sqlx::test(migrations = false)]
    async fn a_save_from_a_mark_no_longer_stored_conflicts_and_writes_nothing(pool: PgPool) {
        let setup = setup(&pool).await;
        let sent_at = Utc::now() - TimeDelta::minutes(10);
        let mut invoice = marked(&setup, 1, sent_at).await;
        let stored_at = invoice.unanswered_cancellation().unwrap().sent_at;

        let found = setup
            .repository
            .find_by_id(setup.company_id, invoice.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            found.unanswered_cancellation(),
            invoice.unanswered_cancellation()
        );

        invoice.record_failed_status_query(Utc::now()).unwrap();
        let stale = setup
            .repository
            .save_with_mark(
                &invoice,
                Some(IssueStatus::Authorized),
                None,
                &[],
                &action(invoice.id()),
            )
            .await;
        assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
        let unchanged = setup
            .repository
            .find_by_id(setup.company_id, invoice.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            unchanged.unanswered_cancellation().unwrap().failed_queries,
            0
        );

        setup
            .repository
            .save_with_mark(
                &invoice,
                Some(IssueStatus::Authorized),
                Some(stored_at),
                &[],
                &action(invoice.id()),
            )
            .await
            .unwrap();
        let counted = setup
            .repository
            .find_by_id(setup.company_id, invoice.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            counted.unanswered_cancellation(),
            invoice.unanswered_cancellation()
        );
        assert_eq!(counted.unanswered_cancellation().unwrap().failed_queries, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_marks_older_than_asked_oldest_first_and_only_of_the_company(pool: PgPool) {
        let setup = setup(&pool).await;
        let other = self::setup(&pool).await;
        let now = Utc::now();
        let newer = marked(&setup, 1, now - TimeDelta::minutes(5)).await;
        let older = marked(&setup, 2, now - TimeDelta::minutes(20)).await;
        marked(&setup, 3, now - TimeDelta::minutes(1)).await;
        authorized(&setup, 4).await;
        marked(&other, 1, now - TimeDelta::minutes(30)).await;

        let listed = setup
            .repository
            .unanswered_cancellations(setup.company_id, now - TimeDelta::minutes(3))
            .await
            .unwrap();

        let ids: Vec<Uuid> = listed.iter().map(Invoice::id).collect();
        assert_eq!(ids, [older.id(), newer.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_letter_takes_its_sequence_once_and_is_settled_once(pool: PgPool) {
        let setup = setup(&pool).await;
        let repository = &setup.repository;
        let note = authorized(&setup, 1).await;
        let now = Utc::now();
        let letter = |letters: &[InvoiceCorrection]| {
            InvoiceCorrection::send(
                &note,
                letters,
                "A placa correta é ABC1D23".to_string(),
                Some(Uuid::now_v7()),
                now - TimeDelta::minutes(5),
            )
            .unwrap()
        };
        let mut first = letter(&[]);
        let mut second = letter(std::slice::from_ref(&first));

        let written = outbox_types(&pool).await.len();
        repository
            .register_correction(&first, &action(note.id()))
            .await
            .unwrap();
        for refused in [&first, &second] {
            assert!(matches!(
                repository
                    .register_correction(refused, &action(note.id()))
                    .await,
                Err(RepositoryError::Conflict(_))
            ));
        }
        assert_eq!(outbox_types(&pool).await.len(), written + 1);
        let waiting = repository
            .sending_corrections(setup.company_id, now)
            .await
            .unwrap();
        assert_eq!(waiting, [first.clone()]);
        assert!(
            repository
                .sending_corrections(Uuid::now_v7(), now)
                .await
                .unwrap()
                .is_empty()
        );

        first.record_failed_query(now);
        repository
            .save_correction(&first, None, None)
            .await
            .unwrap();
        first.reject("501", "Rejeição");
        repository
            .save_correction(&first, None, Some(&action(note.id())))
            .await
            .unwrap();
        repository
            .register_correction(&second, &action(note.id()))
            .await
            .unwrap();
        second.register(
            "135",
            "Evento registrado",
            crate::enterprise::entities::correction::CorrectionProtocol {
                number: "141260000000088".to_string(),
                registered_at: now,
            },
        );
        repository
            .save_correction(&second, Some("<procEventoNFe/>"), None)
            .await
            .unwrap();
        assert!(matches!(
            repository.save_correction(&first, None, None).await,
            Err(RepositoryError::Conflict(_))
        ));
        let mut reused = letter(std::slice::from_ref(&first));
        assert_eq!(reused.sequence, first.sequence);
        reused.sent_at = first.sent_at + TimeDelta::minutes(1);
        repository
            .register_correction(&reused, &action(note.id()))
            .await
            .unwrap();

        assert_eq!(
            repository
                .corrections(setup.company_id, note.id())
                .await
                .unwrap(),
            [second, reused, first]
        );
        let xml = |company_id: Uuid, sequence: i16| {
            repository.correction_xml(company_id, note.id(), sequence)
        };
        assert_eq!(
            xml(setup.company_id, 2).await.unwrap().unwrap(),
            b"<procEventoNFe/>"
        );
        assert!(xml(setup.company_id, 1).await.unwrap().is_none());
        assert!(xml(Uuid::now_v7(), 2).await.unwrap().is_none());
    }

    async fn rejected(setup: &Setup, number: i64) -> Invoice {
        let mut invoice = issued(setup, number, Uuid::now_v7());
        setup
            .repository
            .register_issued(&invoice, number, &action(invoice.id()))
            .await
            .unwrap();
        invoice
            .record_answer(answer(SefazStep::Transmission, IssueStatus::Rejected, "1"))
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
        invoice
    }

    fn voiding(setup: &Setup, first: i64, last: i64) -> NumberVoiding {
        NumberVoiding::send(
            setup.company_id,
            NumberRange {
                environment: NfeEnvironment::Homologation,
                series: 1,
                first,
                last,
            },
            "Números pulados no sistema".to_string(),
            Some(Uuid::now_v7()),
            Utc::now() - TimeDelta::minutes(5),
        )
    }

    #[sqlx::test(migrations = false)]
    async fn a_voiding_waits_for_a_retry_that_holds_its_note(pool: PgPool) {
        let setup = setup(&pool).await;
        let note = rejected(&setup, 1).await;
        let mut registered = voiding(&setup, 1, 1);
        setup
            .repository
            .register_voiding(&registered, "PR", &action(registered.id))
            .await
            .unwrap();
        registered.register(
            "102",
            "Homologado",
            crate::enterprise::entities::number_voiding::VoidingProtocol {
                number: "141260000000102".to_string(),
                registered_at: Utc::now(),
            },
        );
        let mut retry = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM fiscal.invoices WHERE id = $1 FOR UPDATE")
            .bind(note.id())
            .fetch_one(&mut *retry)
            .await
            .unwrap();
        let saving = tokio::spawn({
            let repository = PgInvoiceRepository::new(pool.clone());
            let mut voided = note.clone();
            voided.void().unwrap();
            async move {
                repository
                    .save_voiding(
                        &registered,
                        Some("<ProcInutNFe/>"),
                        None,
                        &[(voided, action(note.id()))],
                    )
                    .await
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(!saving.is_finished());

        for statement in [
            "SELECT 1 FROM fiscal.issued_invoices WHERE status = 'rejected' FOR UPDATE NOWAIT",
            "SELECT 1 FROM fiscal.number_voidings WHERE status = 'sending' FOR UPDATE NOWAIT",
        ] {
            let free = sqlx::query(statement).fetch_all(&mut *retry).await;
            assert_eq!(free.unwrap().len(), 1, "{statement}");
        }
        retry.commit().await.unwrap();
        saving.await.unwrap().unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_next_free_number_leaves_the_live_voidings_of_its_environment_and_series(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        for (environment, series, first, last, status) in [
            ("homologation", 2, 10, 12, "sending"),
            ("homologation", 2, 13, 15, "sending"),
            ("production", 2, 20, 21, "sending"),
            ("homologation", 3, 1, 7, "rejected"),
        ] {
            sqlx::query(
                "INSERT INTO fiscal.number_voidings
                   (id, company_id, environment, series, first_number, last_number, year, reason,
                    status, sent_at, code, message)
                 VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, 2026,
                         'Números pulados no sistema', $6, now(),
                         CASE WHEN $6 = 'rejected' THEN '241' END,
                         CASE WHEN $6 = 'rejected' THEN 'Recusada' END)",
            )
            .bind(setup.company_id)
            .bind(environment)
            .bind(series)
            .bind(first)
            .bind(last)
            .bind(status)
            .execute(&pool)
            .await
            .unwrap();
        }
        let (own, stranger) = (setup.company_id, Uuid::now_v7());
        let (test, production) = (NfeEnvironment::Homologation, NfeEnvironment::Production);

        for (company_id, environment, series, number, free) in [
            (own, test, 2, 6, 6),
            (own, test, 2, 9, 9),
            (own, test, 2, 10, 16),
            (own, test, 2, 12, 16),
            (own, test, 2, 13, 16),
            (own, test, 2, 15, 16),
            (own, test, 2, 16, 16),
            (own, production, 2, 10, 10),
            (own, production, 2, 20, 22),
            (own, test, 3, 1, 1),
            (own, test, 1, 10, 10),
            (stranger, test, 2, 10, 10),
        ] {
            assert_eq!(
                setup
                    .repository
                    .next_free_number(company_id, environment, series, number)
                    .await
                    .unwrap(),
                free,
                "{environment:?} {series} {number}"
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn numbers_are_voided_once_with_their_rejected_notes(pool: PgPool) {
        let setup = setup(&pool).await;
        let repository = &setup.repository;
        let note = rejected(&setup, 1).await;
        rejected(&setup, 2).await;
        authorized(&setup, 3).await;
        let mut first = voiding(&setup, 1, 1);
        let taken = [
            voiding(&setup, 1, 3),
            voiding(&setup, 4, 4),
            NumberVoiding {
                range: NumberRange {
                    series: 2,
                    ..first.range
                },
                ..voiding(&setup, 1, 1)
            },
            NumberVoiding {
                range: NumberRange {
                    environment: NfeEnvironment::Production,
                    ..first.range
                },
                ..voiding(&setup, 1, 1)
            },
        ];

        assert_eq!(
            repository
                .number_in_use(setup.company_id, &taken[0].range)
                .await
                .unwrap(),
            Some((3, IssueStatus::Authorized))
        );
        let written = outbox_types(&pool).await.len();
        for refused in &taken {
            assert!(matches!(
                repository
                    .register_voiding(refused, "PR", &action(refused.id))
                    .await,
                Err(RepositoryError::Conflict(_))
            ));
        }
        assert!(matches!(
            repository
                .register_voiding(&first, "SP", &action(first.id))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(outbox_types(&pool).await.len(), written);
        repository
            .register_voiding(&first, "PR", &action(first.id))
            .await
            .unwrap();
        assert_eq!(outbox_types(&pool).await.len(), written + 1);
        assert!(matches!(
            repository
                .register_voiding(&voiding(&setup, 1, 2), "PR", &action(first.id))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert_eq!(
            repository
                .sending_voidings(setup.company_id, Utc::now())
                .await
                .unwrap(),
            [first.clone()]
        );

        let mut again = note.clone();
        let issue = note.issue().unwrap();
        again
            .retry(
                issue.tax_rule_id,
                issue.tax_rule_version_id,
                1,
                date("2026-10-16"),
                Utc::now(),
                None,
            )
            .unwrap();
        assert!(matches!(
            repository
                .save(&again, Some(IssueStatus::Rejected), &[], &action(note.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));

        let notes = repository
            .rejected_in_range(setup.company_id, &first.range)
            .await
            .unwrap();
        assert_eq!(
            notes.iter().map(Invoice::id).collect::<Vec<_>>(),
            [note.id()]
        );
        let mut voided = notes[0].clone();
        voided.void().unwrap();
        first.register(
            "102",
            "Homologado",
            crate::enterprise::entities::number_voiding::VoidingProtocol {
                number: "141260000000102".to_string(),
                registered_at: Utc::now(),
            },
        );
        let save = async || {
            repository
                .save_voiding(
                    &first,
                    Some("<ProcInutNFe/>"),
                    Some(&action(first.id)),
                    &[(voided.clone(), action(note.id()))],
                )
                .await
        };
        save().await.unwrap();
        assert!(matches!(save().await, Err(RepositoryError::Conflict(_))));

        let stored = repository
            .find_by_id(setup.company_id, note.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.status(), Some(IssueStatus::Voided));
        assert_eq!(
            repository
                .find_voiding(setup.company_id, first.id)
                .await
                .unwrap(),
            Some(first.clone())
        );
        assert_eq!(
            repository
                .voiding_xml(setup.company_id, first.id)
                .await
                .unwrap()
                .unwrap(),
            b"<ProcInutNFe/>"
        );
        let stranger = Uuid::now_v7();
        assert!(
            repository
                .find_voiding(stranger, first.id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .voiding_xml(stranger, first.id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .overlapping_voiding(stranger, &first.range)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            repository
                .overlapping_voiding(setup.company_id, &voiding(&setup, 1, 2).range)
                .await
                .unwrap()
                .map(|voiding| voiding.id),
            Some(first.id)
        );
        repository
            .register_voiding(&voiding(&setup, 2, 2), "PR", &action(first.id))
            .await
            .unwrap();
        let page = shared_kernel::PageRequest::new(None, Some(1)).unwrap();
        let listed = repository.voidings(setup.company_id, &page).await.unwrap();
        assert_eq!((listed.items.len(), listed.total), (1, 2));
        assert_eq!(repository.voidings(stranger, &page).await.unwrap().total, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_with_an_unanswered_cancellation_takes_no_letter(pool: PgPool) {
        let setup = setup(&pool).await;
        let note = authorized(&setup, 1).await;
        let letter = InvoiceCorrection::send(
            &note,
            &[],
            "A placa correta é ABC1D23".to_string(),
            None,
            Utc::now(),
        )
        .unwrap();
        let mut stored = note.clone();
        stored
            .mark_cancellation_unanswered("Venda desfeita a pedido do comprador", Utc::now())
            .unwrap();
        setup
            .repository
            .save_with_mark(
                &stored,
                Some(IssueStatus::Authorized),
                None,
                &[],
                &action(note.id()),
            )
            .await
            .unwrap();

        assert!(matches!(
            setup
                .repository
                .register_correction(&letter, &action(note.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            setup
                .repository
                .corrections(setup.company_id, note.id())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_mark_with_only_one_of_its_columns_is_read_as_no_mark(pool: PgPool) {
        let setup = setup(&pool).await;
        let reason_only = authorized(&setup, 1).await;
        let time_only = authorized(&setup, 2).await;
        sqlx::query(
            "UPDATE fiscal.issued_invoices SET unanswered_cancel_reason = 'Venda desfeita pelo comprador'
             WHERE invoice_id = $1",
        )
        .bind(reason_only.id())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE fiscal.issued_invoices SET unanswered_cancel_sent_at = now() - interval '1 hour'
             WHERE invoice_id = $1",
        )
        .bind(time_only.id())
        .execute(&pool)
        .await
        .unwrap();

        for invoice in [&reason_only, &time_only] {
            let found = setup
                .repository
                .find_by_id(setup.company_id, invoice.id())
                .await
                .unwrap()
                .unwrap();
            assert!(found.unanswered_cancellation().is_none());
        }
    }

    fn with_plates(invoice: Invoice, plates: &[(VehicleRole, &str, &str)]) -> Invoice {
        invoice.with_vehicles(
            plates
                .iter()
                .map(|(role, plate, uf)| NoteVehicle {
                    role: *role,
                    plate: plate.to_string(),
                    uf: VehicleUf::new(plate, uf).unwrap(),
                })
                .collect(),
        )
    }

    async fn settle(setup: &Setup, invoice: &Invoice, number: i64, result: IssueStatus) {
        setup
            .repository
            .register_issued(invoice, number, &action(invoice.id()))
            .await
            .unwrap();
        let mut answered = invoice.clone();
        answered
            .record_answer(answer(SefazStep::Transmission, result, "1"))
            .unwrap();
        setup
            .repository
            .save(
                &answered,
                Some(IssueStatus::Processing),
                &[],
                &action(invoice.id()),
            )
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_notes_plates_are_kept_in_order_and_the_last_uf_of_a_plate_is_found(pool: PgPool) {
        let setup = setup(&pool).await;
        let other = self::setup(&pool).await;
        let first = with_plates(
            issued(&setup, 1, Uuid::now_v7()),
            &[
                (VehicleRole::Tractor, "ABC-1D23", "PR"),
                (VehicleRole::Trailer, "XYZ9K87", "PR"),
            ],
        );
        settle(&setup, &first, 1, IssueStatus::Authorized).await;
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let second = with_plates(
            issued(&setup, 2, Uuid::now_v7()),
            &[(VehicleRole::Tractor, "abc1d23", "SP")],
        );
        settle(&setup, &second, 2, IssueStatus::Authorized).await;
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let rejected = with_plates(
            issued(&setup, 3, Uuid::now_v7()),
            &[(VehicleRole::Tractor, "ABC1D23", "RS")],
        );
        settle(&setup, &rejected, 3, IssueStatus::Rejected).await;
        let foreign = with_plates(
            issued(&other, 1, Uuid::now_v7()),
            &[(VehicleRole::Trailer, "XYZ9K87", "RJ")],
        );
        settle(&other, &foreign, 1, IssueStatus::Authorized).await;

        let found = setup
            .repository
            .find_by_id(setup.company_id, first.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            found.issue().unwrap().vehicles,
            first.issue().unwrap().vehicles
        );

        let last = setup
            .repository
            .last_vehicle_ufs(
                setup.company_id,
                &[
                    "ABC1D23".to_string(),
                    "XYZ9K87".to_string(),
                    "NOP0Q00".to_string(),
                ],
            )
            .await
            .unwrap();
        assert_eq!(last.len(), 2);
        assert_eq!(last["ABC1D23"].as_str(), "SP");
        assert_eq!(last["XYZ9K87"].as_str(), "PR");
    }

    const N1_VERSION: i64 = 20_261_216_170_000;
    const N1_DOWN: &str =
        include_str!("../../../migrations/20261216170000_add_production_numbering.down.sql");

    const N2_VERSION: i64 = 20_261_216_180_000;
    const N2_DOWN: &str =
        include_str!("../../../migrations/20261216180000_swap_invoice_number_key.down.sql");

    async fn applied(pool: &PgPool, version: i64) -> bool {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM fiscal._sqlx_migrations WHERE version = $1)",
        )
        .bind(version)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    const T1_VERSION: i64 = 20_261_216_190_000;
    const T1_DOWN: &str =
        include_str!("../../../migrations/20261216190000_add_tax_rule_versions.down.sql");

    const EMPTY_START_VERSION: i64 = 20_261_217_100_000;
    const EMPTY_START_DOWN: &str =
        include_str!("../../../migrations/20261217100000_profile_numbering_starts_empty.down.sql");

    async fn revert_empty_start(pool: &PgPool) -> sqlx::Result<()> {
        if !applied(pool, EMPTY_START_VERSION).await {
            return Ok(());
        }
        let mut tx = pool.begin().await?;
        sqlx::raw_sql(EMPTY_START_DOWN).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM fiscal._sqlx_migrations WHERE version = $1")
            .bind(EMPTY_START_VERSION)
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }

    async fn revert_t1(pool: &PgPool) -> sqlx::Result<()> {
        revert_empty_start(pool).await?;
        if !applied(pool, T1_VERSION).await {
            return Ok(());
        }
        let mut tx = pool.begin().await?;
        sqlx::query(
            "UPDATE fiscal.tax_rules r
             SET nature = v.nature, cfop = v.cfop, taxes = v.taxes,
                 additional_info = v.additional_info
             FROM fiscal.tax_rule_versions v
             WHERE v.id = r.id AND r.nature IS NULL",
        )
        .execute(&mut *tx)
        .await?;
        sqlx::raw_sql(T1_DOWN).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM fiscal._sqlx_migrations WHERE version = $1")
            .bind(T1_VERSION)
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }

    async fn revert_n2(pool: &PgPool) -> sqlx::Result<()> {
        revert_t1(pool).await?;
        if !applied(pool, N2_VERSION).await {
            return Ok(());
        }
        let mut tx = pool.begin().await?;
        sqlx::raw_sql(N2_DOWN).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM fiscal._sqlx_migrations WHERE version = $1")
            .bind(N2_VERSION)
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }

    async fn clear_production_counter(pool: &PgPool) {
        sqlx::query("UPDATE fiscal.profiles SET next_production_number = NULL")
            .execute(pool)
            .await
            .unwrap();
    }

    async fn revert_n1(pool: &PgPool) -> sqlx::Result<()> {
        revert_n2(pool).await?;
        let mut tx = pool.begin().await?;
        sqlx::raw_sql(N1_DOWN).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM fiscal._sqlx_migrations WHERE version = $1")
            .bind(N1_VERSION)
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }

    fn in_environment(setup: &Setup, number: i64, environment: NfeEnvironment) -> Invoice {
        Invoice::issued(IssuedDraft {
            company_id: setup.company_id,
            number,
            series: 1,
            issuer_document: document(COMPANY_CNPJ),
            issuer_name: "Cerealista Boa Safra Ltda".to_string(),
            recipient_document: document(FARMER_CPF),
            issued_on: date("2026-10-15"),
            total: 6_500_000,
            sale_id: Uuid::now_v7(),
            environment,
            tax_rule_id: setup.rule_id,
            additional_info: None,
        })
        .unwrap()
        .with_rule_version(setup.rule_id, 0)
    }

    async fn environment_column(pool: &PgPool, id: Uuid) -> Option<String> {
        sqlx::query_scalar("SELECT environment FROM fiscal.invoices WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn n1_copies_each_issued_notes_environment_and_starts_production_empty(pool: PgPool) {
        let setup = setup(&pool).await;
        let note = in_environment(&setup, 1, NfeEnvironment::Homologation);
        setup
            .repository
            .register_issued(&note, 1, &action(note.id()))
            .await
            .unwrap();
        let received = received(setup.company_id, None);
        setup
            .repository
            .register_received(&received, &[], &action(received.id()), None)
            .await
            .unwrap();
        clear_production_counter(&pool).await;
        revert_n1(&pool).await.unwrap();

        crate::migrate(&pool).await.unwrap();

        assert_eq!(
            environment_column(&pool, note.id()).await.as_deref(),
            Some("homologation")
        );
        assert_eq!(environment_column(&pool, received.id()).await, None);
        let (homologation, production): (i64, Option<i64>) = sqlx::query_as(
            "SELECT next_number, next_production_number FROM fiscal.profiles WHERE company_id = $1",
        )
        .bind(setup.company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((homologation, production), (2, None));
        let highest: Option<i64> = sqlx::query_scalar(
            "SELECT max(CASE WHEN number ~ '^[0-9]{1,9}$' THEN number::bigint END)
             FROM fiscal.invoices
             WHERE company_id = $1 AND environment = 'homologation'
               AND CASE WHEN series ~ '^[0-9]{1,3}$' THEN series::int END = 1",
        )
        .bind(setup.company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(highest.unwrap() < homologation);
    }

    #[sqlx::test(migrations = false)]
    async fn n1_refuses_a_note_that_was_not_issued_but_would_get_an_environment(pool: PgPool) {
        let setup = setup(&pool).await;
        let received = received(setup.company_id, None);
        setup
            .repository
            .register_received(&received, &[], &action(received.id()), None)
            .await
            .unwrap();
        clear_production_counter(&pool).await;
        revert_n1(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO fiscal.issued_invoices
               (invoice_id, sale_id, status, environment, tax_rule_id, processing_since)
             VALUES ($1, $2, 'processing', 'homologation', $3, now())",
        )
        .bind(received.id())
        .bind(Uuid::now_v7())
        .bind(setup.rule_id)
        .execute(&pool)
        .await
        .unwrap();

        let refused = crate::migrate(&pool).await;

        assert!(
            refused.as_ref().is_err_and(|error| error
                .to_string()
                .contains("not issued carries an environment")),
            "{refused:?}"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn n1_refuses_to_run_when_a_production_note_exists(pool: PgPool) {
        let setup = setup(&pool).await;
        let note = in_environment(&setup, 1, NfeEnvironment::Homologation);
        setup
            .repository
            .register_issued(&note, 1, &action(note.id()))
            .await
            .unwrap();
        clear_production_counter(&pool).await;
        revert_n1(&pool).await.unwrap();
        sqlx::query("UPDATE fiscal.issued_invoices SET environment = 'production'")
            .execute(&pool)
            .await
            .unwrap();

        let refused = crate::migrate(&pool).await;

        assert!(
            refused
                .as_ref()
                .is_err_and(|error| error.to_string().contains("AC-22")),
            "{refused:?}"
        );
        let applied: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM fiscal._sqlx_migrations WHERE version = $1)",
        )
        .bind(N1_VERSION)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(!applied);
    }

    #[sqlx::test(migrations = false)]
    async fn the_empty_start_keeps_every_stored_series_and_counter(pool: PgPool) {
        let setup = setup(&pool).await;
        revert_empty_start(&pool).await.unwrap();
        sqlx::query(
            "UPDATE fiscal.profiles SET series = 950, next_number = 77, next_production_number = NULL
             WHERE company_id = $1",
        )
        .bind(setup.company_id)
        .execute(&pool)
        .await
        .unwrap();

        crate::migrate(&pool).await.unwrap();

        let stored: (Option<i32>, Option<i64>, Option<i64>) = sqlx::query_as(
            "SELECT series, next_number, next_production_number FROM fiscal.profiles
             WHERE company_id = $1",
        )
        .bind(setup.company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, (Some(950), Some(77), None));
        let columns: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT column_name::text, is_nullable::text, column_default::text
             FROM information_schema.columns
             WHERE table_schema = 'fiscal' AND table_name = 'profiles'
               AND column_name IN ('series', 'next_number', 'next_production_number')
             ORDER BY column_name",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            columns,
            [
                ("next_number".to_string(), "YES".to_string(), None),
                (
                    "next_production_number".to_string(),
                    "YES".to_string(),
                    None
                ),
                ("series".to_string(), "YES".to_string(), None),
            ]
        );
        for (series, accepted) in [(0, true), (999, true), (1000, false), (-1, false)] {
            let saved = sqlx::query("UPDATE fiscal.profiles SET series = $1 WHERE company_id = $2")
                .bind(series)
                .bind(setup.company_id)
                .execute(&pool)
                .await;
            assert_eq!(saved.is_ok(), accepted, "series {series}");
        }
        for (counter, accepted) in [(1_000_000_000_i64, true), (1_000_000_001, false)] {
            let saved = sqlx::query(
                "UPDATE fiscal.profiles SET next_number = $1, next_production_number = $1
                 WHERE company_id = $2",
            )
            .bind(counter)
            .bind(setup.company_id)
            .execute(&pool)
            .await;
            assert_eq!(saved.is_ok(), accepted, "counter {counter}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_empty_start_cannot_be_reverted_with_an_empty_series_counter_or_series_zero(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        for change in [
            "UPDATE fiscal.profiles SET series = NULL, next_number = 1 WHERE company_id = $1",
            "UPDATE fiscal.profiles SET series = 1, next_number = NULL WHERE company_id = $1",
            "UPDATE fiscal.profiles SET series = 0, next_number = 1 WHERE company_id = $1",
            "UPDATE fiscal.profiles SET series = 1, next_number = 1000000000 WHERE company_id = $1",
        ] {
            sqlx::query(change)
                .bind(setup.company_id)
                .execute(&pool)
                .await
                .unwrap();

            let refused = revert_empty_start(&pool).await;

            assert!(
                refused
                    .as_ref()
                    .is_err_and(|error| error.to_string().contains("cannot be reverted")),
                "{change}: {refused:?}"
            );
        }
        sqlx::query("UPDATE fiscal.profiles SET series = 1, next_number = 1 WHERE company_id = $1")
            .bind(setup.company_id)
            .execute(&pool)
            .await
            .unwrap();
        revert_empty_start(&pool).await.unwrap();
        crate::migrate(&pool).await.unwrap();
    }

    async fn issued_count(pool: &PgPool, company_id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM fiscal.invoices WHERE company_id = $1 AND direction = 'issued'",
        )
        .bind(company_id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn an_update_of_a_counter_read_before_the_first_note_committed_is_refused_at_save(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        let profiles = PgFiscalProfileRepository::new(pool.clone());
        let read = profiles.find(setup.company_id).await.unwrap().unwrap();
        let note = in_environment(&setup, 1, NfeEnvironment::Homologation);
        setup
            .repository
            .register_issued(&note, 1, &action(note.id()))
            .await
            .unwrap();
        let mut changed = read.clone();
        changed
            .change(ProfileData {
                next_number: Some(500),
                ..read.data()
            })
            .unwrap();

        let refused = profiles
            .save_update(
                &changed,
                CounterChanges {
                    homologation: true,
                    production: false,
                },
                &action(setup.company_id),
            )
            .await;

        assert!(
            matches!(&refused, Err(RepositoryError::Conflict(name)) if name == COUNTER_LOCKED_CONFLICT),
            "{refused:?}"
        );
        let stored = profiles.find(setup.company_id).await.unwrap().unwrap();
        assert_eq!(stored.next_number(), Some(2));

        changed
            .change(ProfileData {
                next_number: stored.next_number(),
                next_production_number: Some(77),
                ..changed.data()
            })
            .unwrap();
        profiles
            .save_update(
                &changed,
                CounterChanges {
                    homologation: false,
                    production: true,
                },
                &action(setup.company_id),
            )
            .await
            .unwrap();
        let stored = profiles.find(setup.company_id).await.unwrap().unwrap();
        assert_eq!(
            (stored.next_number(), stored.next_production_number()),
            (Some(2), Some(77))
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_counter_set_between_numbering_and_saving_the_note_makes_the_note_conflict(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        let profiles = PgFiscalProfileRepository::new(pool.clone());
        let read = profiles.find(setup.company_id).await.unwrap().unwrap();
        let (_, number) = read.numbering(NfeEnvironment::Homologation).unwrap();
        let mut owner_set = read.clone();
        owner_set
            .change(ProfileData {
                next_number: Some(500),
                ..read.data()
            })
            .unwrap();
        profiles
            .save_update(
                &owner_set,
                CounterChanges {
                    homologation: true,
                    production: false,
                },
                &action(setup.company_id),
            )
            .await
            .unwrap();
        let note = in_environment(&setup, number, NfeEnvironment::Homologation);

        let refused = setup
            .repository
            .register_issued(&note, number, &action(note.id()))
            .await;

        assert!(
            matches!(&refused, Err(RepositoryError::Conflict(_))),
            "{refused:?}"
        );
        assert_eq!(issued_count(&pool, setup.company_id).await, 0);
        let stored = profiles.find(setup.company_id).await.unwrap().unwrap();
        assert_eq!(stored.next_number(), Some(500));
    }

    #[sqlx::test(migrations = false)]
    async fn a_series_changed_between_reading_and_numbering_makes_the_note_conflict(pool: PgPool) {
        let setup = setup(&pool).await;
        let profiles = PgFiscalProfileRepository::new(pool.clone());
        let read = profiles.find(setup.company_id).await.unwrap().unwrap();
        let (_, number) = read.numbering(NfeEnvironment::Homologation).unwrap();
        let mut owner_set = read.clone();
        owner_set
            .change(ProfileData {
                series: Some(2),
                next_number: Some(number),
                ..read.data()
            })
            .unwrap();
        profiles
            .save_update(
                &owner_set,
                CounterChanges {
                    homologation: false,
                    production: false,
                },
                &action(setup.company_id),
            )
            .await
            .unwrap();
        let note = in_environment(&setup, number, NfeEnvironment::Homologation);

        let refused = setup
            .repository
            .register_issued(&note, number, &action(note.id()))
            .await;

        assert!(
            matches!(&refused, Err(RepositoryError::Conflict(name)) if name == "fiscal.profiles.next_number"),
            "{refused:?}"
        );
        assert_eq!(issued_count(&pool, setup.company_id).await, 0);
        let stored = profiles.find(setup.company_id).await.unwrap().unwrap();
        assert_eq!(
            (stored.series(), stored.next_number()),
            (Some(2), Some(number))
        );
    }

    #[sqlx::test(migrations = false)]
    async fn n1_cannot_be_reverted_once_production_numbering_is_in_use(pool: PgPool) {
        let setup = setup(&pool).await;
        let production = in_environment(&setup, 1, NfeEnvironment::Production);
        setup
            .repository
            .register_issued(&production, 1, &action(production.id()))
            .await
            .unwrap();

        let with_note = revert_n1(&pool).await;
        assert!(
            with_note
                .as_ref()
                .is_err_and(|error| error.to_string().contains("production numbering is in use")),
            "{with_note:?}"
        );

        sqlx::query("DELETE FROM fiscal.invoices WHERE id = $1")
            .bind(production.id())
            .execute(&pool)
            .await
            .unwrap();
        let with_counter = revert_n1(&pool).await;
        assert!(
            with_counter
                .as_ref()
                .is_err_and(|error| error.to_string().contains("production numbering is in use")),
            "{with_counter:?}"
        );

        clear_production_counter(&pool).await;
        revert_n1(&pool).await.unwrap();
        crate::migrate(&pool).await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn a_production_note_takes_the_production_counter_and_keeps_its_environment(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        let production = in_environment(&setup, 1, NfeEnvironment::Production);

        setup
            .repository
            .register_issued(&production, 1, &action(production.id()))
            .await
            .unwrap();
        let again = in_environment(&setup, 1, NfeEnvironment::Production);
        let stale = setup
            .repository
            .register_issued(&again, 1, &action(again.id()))
            .await;

        assert!(matches!(
            stale,
            Err(RepositoryError::Conflict(name)) if name == "fiscal.profiles.next_production_number"
        ));
        let profile = PgFiscalProfileRepository::new(pool.clone())
            .find(setup.company_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(profile.next_production_number(), Some(2));
        assert_eq!(profile.next_number(), Some(1));
        assert_eq!(
            environment_column(&pool, production.id()).await.as_deref(),
            Some("production")
        );
        assert!(
            setup
                .repository
                .has_issued(setup.company_id, NfeEnvironment::Production, 1)
                .await
                .unwrap()
        );
        assert!(
            !setup
                .repository
                .has_issued(setup.company_id, NfeEnvironment::Homologation, 1)
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn each_counter_is_locked_only_by_the_notes_of_its_own_environment(pool: PgPool) {
        let setup = setup(&pool).await;
        let production = in_environment(&setup, 1, NfeEnvironment::Production);
        setup
            .repository
            .register_issued(&production, 1, &action(production.id()))
            .await
            .unwrap();
        let profiles = PgFiscalProfileRepository::new(pool.clone());
        let stored = profiles.find(setup.company_id).await.unwrap().unwrap();
        let changed = FiscalProfile::restore(FiscalProfileRecord {
            company_id: setup.company_id,
            data: ProfileData {
                next_number: Some(500),
                next_production_number: Some(77),
                ..stored.data()
            },
            environment: stored.environment(),
            certificate: stored.certificate().cloned(),
            updated_at: Utc::now(),
        })
        .unwrap();

        profiles
            .save_update(
                &changed,
                CounterChanges::default(),
                &action(setup.company_id),
            )
            .await
            .unwrap();

        let saved = profiles.find(setup.company_id).await.unwrap().unwrap();
        assert_eq!(saved.next_number(), Some(500));
        assert_eq!(saved.next_production_number(), Some(2));
    }

    async fn issue_in(setup: &Setup, number: i64, environment: NfeEnvironment) -> Invoice {
        let note = in_environment(setup, number, environment);
        setup
            .repository
            .register_issued(&note, number, &action(note.id()))
            .await
            .unwrap();
        note
    }

    #[sqlx::test(migrations = false)]
    async fn the_same_number_lives_once_in_each_environment(pool: PgPool) {
        let setup = setup(&pool).await;
        let homologation = issue_in(&setup, 1, NfeEnvironment::Homologation).await;
        let production = issue_in(&setup, 1, NfeEnvironment::Production).await;

        assert_eq!(homologation.number(), production.number());
        assert_eq!(homologation.series(), production.series());
        let twin = in_environment(&setup, 1, NfeEnvironment::Production);
        sqlx::query("UPDATE fiscal.profiles SET next_production_number = 1 WHERE company_id = $1")
            .bind(setup.company_id)
            .execute(&pool)
            .await
            .unwrap();
        let refused = setup
            .repository
            .register_issued(&twin, 1, &action(twin.id()))
            .await;
        assert!(matches!(
            refused,
            Err(RepositoryError::Conflict(name)) if name == "invoices_environment_number_key"
        ));
    }

    async fn refused_up(pool: &PgPool, message: &str) {
        let refused = crate::migrate(pool).await;
        assert!(
            refused
                .as_ref()
                .is_err_and(|error| error.to_string().contains(message)),
            "{refused:?}"
        );
        assert!(!applied(pool, N2_VERSION).await);
    }

    #[sqlx::test(migrations = false)]
    async fn n2_refuses_an_issued_note_without_environment(pool: PgPool) {
        let setup = setup(&pool).await;
        let note = issue_in(&setup, 1, NfeEnvironment::Homologation).await;
        revert_n2(&pool).await.unwrap();
        sqlx::query("UPDATE fiscal.invoices SET environment = NULL WHERE id = $1")
            .bind(note.id())
            .execute(&pool)
            .await
            .unwrap();

        refused_up(&pool, "an issued note has no environment").await;
    }

    #[sqlx::test(migrations = false)]
    async fn n2_refuses_an_environment_that_differs_from_the_issue(pool: PgPool) {
        let setup = setup(&pool).await;
        let note = issue_in(&setup, 1, NfeEnvironment::Homologation).await;
        revert_n2(&pool).await.unwrap();
        sqlx::query("UPDATE fiscal.invoices SET environment = 'production' WHERE id = $1")
            .bind(note.id())
            .execute(&pool)
            .await
            .unwrap();

        refused_up(&pool, "differs from its issue").await;
    }

    #[sqlx::test(migrations = false)]
    async fn n2_refuses_a_received_note_with_an_environment(pool: PgPool) {
        let setup = setup(&pool).await;
        let received = received(setup.company_id, None);
        setup
            .repository
            .register_received(&received, &[], &action(received.id()), None)
            .await
            .unwrap();
        revert_n2(&pool).await.unwrap();
        sqlx::query("UPDATE fiscal.invoices SET environment = 'homologation' WHERE id = $1")
            .bind(received.id())
            .execute(&pool)
            .await
            .unwrap();

        refused_up(&pool, "a received note has an environment").await;
    }

    #[sqlx::test(migrations = false)]
    async fn n2_refuses_two_notes_under_the_new_key(pool: PgPool) {
        let setup = setup(&pool).await;
        issue_in(&setup, 1, NfeEnvironment::Homologation).await;
        let second = issue_in(&setup, 2, NfeEnvironment::Homologation).await;
        revert_n2(&pool).await.unwrap();
        sqlx::query("DROP INDEX fiscal.invoices_number_key")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE fiscal.invoices SET number = '1' WHERE id = $1")
            .bind(second.id())
            .execute(&pool)
            .await
            .unwrap();

        refused_up(&pool, "two issued notes share").await;
    }

    #[sqlx::test(migrations = false)]
    async fn n2_goes_down_and_up_again_and_its_down_refuses_numbers_in_both_environments(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        issue_in(&setup, 1, NfeEnvironment::Homologation).await;

        revert_n2(&pool).await.unwrap();
        let old_index: bool = sqlx::query_scalar(
            "SELECT to_regclass('fiscal.invoices_number_key') IS NOT NULL
                AND to_regclass('fiscal.invoices_environment_number_key') IS NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(old_index);
        crate::migrate(&pool).await.unwrap();
        assert!(applied(&pool, N2_VERSION).await);

        issue_in(&setup, 1, NfeEnvironment::Production).await;
        let refused = revert_n2(&pool).await;
        assert!(
            refused
                .as_ref()
                .is_err_and(|error| error.to_string().contains("N2 cannot be reverted")),
            "{refused:?}"
        );
        assert!(applied(&pool, N2_VERSION).await);
    }

    fn with_counters(
        stored: &FiscalProfile,
        next_number: i64,
        next_production_number: i64,
    ) -> FiscalProfile {
        FiscalProfile::restore(FiscalProfileRecord {
            company_id: stored.company_id(),
            data: ProfileData {
                next_number: Some(next_number),
                next_production_number: Some(next_production_number),
                ..stored.data()
            },
            environment: stored.environment(),
            certificate: stored.certificate().cloned(),
            updated_at: Utc::now(),
        })
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_received_note_is_saved_without_an_environment(pool: PgPool) {
        let setup = setup(&pool).await;
        let received = received(setup.company_id, None);

        setup
            .repository
            .register_received(&received, &[], &action(received.id()), None)
            .await
            .unwrap();

        assert_eq!(environment_column(&pool, received.id()).await, None);
        assert!(
            !setup
                .repository
                .has_issued(setup.company_id, NfeEnvironment::Homologation, 1)
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_homologation_note_keeps_its_environment_and_leaves_production_unlocked(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        let note = in_environment(&setup, 1, NfeEnvironment::Homologation);
        setup
            .repository
            .register_issued(&note, 1, &action(note.id()))
            .await
            .unwrap();
        let profiles = PgFiscalProfileRepository::new(pool.clone());
        let stored = profiles.find(setup.company_id).await.unwrap().unwrap();

        profiles
            .save_update(
                &with_counters(&stored, 500, 77),
                CounterChanges::default(),
                &action(setup.company_id),
            )
            .await
            .unwrap();

        assert_eq!(
            environment_column(&pool, note.id()).await.as_deref(),
            Some("homologation")
        );
        let saved = profiles.find(setup.company_id).await.unwrap().unwrap();
        assert_eq!(saved.next_number(), Some(2));
        assert_eq!(saved.next_production_number(), Some(77));
    }

    #[sqlx::test(migrations = false)]
    async fn the_highest_issued_number_reads_any_status_of_its_own_environment_and_series(
        pool: PgPool,
    ) {
        let issuer = setup(&pool).await;
        let other = setup(&pool).await;
        sqlx::query(
            "UPDATE fiscal.profiles SET next_number = 9, next_production_number = 40
             WHERE company_id = $1",
        )
        .bind(issuer.company_id)
        .execute(&pool)
        .await
        .unwrap();
        issue_in(&issuer, 9, NfeEnvironment::Homologation).await;
        let last = issue_in(&issuer, 10, NfeEnvironment::Homologation).await;
        issue_in(&issuer, 40, NfeEnvironment::Production).await;
        let highest = async |company_id, environment, series| {
            issuer
                .repository
                .highest_issued_number(company_id, environment, series)
                .await
                .unwrap()
        };

        for status in ["processing", "authorized", "rejected", "denied", "canceled"] {
            sqlx::query("UPDATE fiscal.issued_invoices SET status = $1 WHERE invoice_id = $2")
                .bind(status)
                .bind(last.id())
                .execute(&pool)
                .await
                .unwrap();
            assert_eq!(
                highest(issuer.company_id, NfeEnvironment::Homologation, 1).await,
                Some(10),
                "{status}"
            );
        }
        assert_eq!(
            highest(issuer.company_id, NfeEnvironment::Production, 1).await,
            Some(40)
        );
        assert_eq!(
            highest(issuer.company_id, NfeEnvironment::Homologation, 2).await,
            None
        );
        assert_eq!(
            highest(other.company_id, NfeEnvironment::Homologation, 1).await,
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_counter_saved_during_an_issue_waits_for_it_and_never_points_to_its_number(
        pool: PgPool,
    ) {
        let setup = setup(&pool).await;
        let profiles = PgFiscalProfileRepository::new(pool.clone());
        let stored = profiles.find(setup.company_id).await.unwrap().unwrap();
        let note = in_environment(&setup, 1, NfeEnvironment::Homologation);

        let mut holding = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE fiscal.issued_invoices IN SHARE MODE")
            .execute(&mut *holding)
            .await
            .unwrap();
        let issuing = tokio::spawn({
            let repository = PgInvoiceRepository::new(pool.clone());
            let note = note.clone();
            async move {
                repository
                    .register_issued(&note, 1, &action(note.id()))
                    .await
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(!issuing.is_finished());
        let saving = tokio::spawn({
            let profiles = PgFiscalProfileRepository::new(pool.clone());
            let company_id = setup.company_id;
            let changed = with_counters(&stored, 1, 1);
            async move {
                profiles
                    .save_update(
                        &changed,
                        CounterChanges {
                            homologation: true,
                            production: false,
                        },
                        &action(company_id),
                    )
                    .await
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(!saving.is_finished());
        holding.commit().await.unwrap();

        issuing.await.unwrap().unwrap();
        assert!(matches!(
            saving.await.unwrap(),
            Err(RepositoryError::Conflict(name)) if name == COUNTER_LOCKED_CONFLICT
        ));
        let kept = profiles.find(setup.company_id).await.unwrap().unwrap();
        assert_eq!(kept.next_number(), Some(2));
    }

    #[sqlx::test(migrations = false)]
    async fn another_companys_notes_lock_neither_counter_nor_has_issued(pool: PgPool) {
        let issuer = setup(&pool).await;
        let other = setup(&pool).await;
        for (number, environment) in [
            (1, NfeEnvironment::Homologation),
            (2, NfeEnvironment::Production),
        ] {
            let note = in_environment(&issuer, number, environment);
            let counter = if environment == NfeEnvironment::Production {
                1
            } else {
                number
            };
            issuer
                .repository
                .register_issued(&note, counter, &action(note.id()))
                .await
                .unwrap();
        }
        let profiles = PgFiscalProfileRepository::new(pool.clone());
        let stored = profiles.find(other.company_id).await.unwrap().unwrap();

        profiles
            .save_update(
                &with_counters(&stored, 500, 77),
                CounterChanges::default(),
                &action(other.company_id),
            )
            .await
            .unwrap();

        for environment in [NfeEnvironment::Homologation, NfeEnvironment::Production] {
            assert!(
                !other
                    .repository
                    .has_issued(other.company_id, environment, 1)
                    .await
                    .unwrap()
            );
        }
        let saved = profiles.find(other.company_id).await.unwrap().unwrap();
        assert_eq!(saved.next_number(), Some(500));
        assert_eq!(saved.next_production_number(), Some(77));
        let untouched = profiles.find(issuer.company_id).await.unwrap().unwrap();
        assert_eq!(untouched.next_number(), Some(2));
        assert_eq!(untouched.next_production_number(), Some(2));
    }

    #[sqlx::test(migrations = false)]
    async fn a_cancellation_is_kept_with_its_answer(pool: PgPool) {
        let setup = setup(&pool).await;
        let mut invoice = issued(&setup, 1, Uuid::now_v7());
        setup
            .repository
            .register_issued(&invoice, 1, &action(invoice.id()))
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

    #[sqlx::test(migrations = false)]
    async fn a_voided_note_is_read_and_can_not_be_sent_again(pool: PgPool) {
        let setup = setup(&pool).await;
        let invoice = issued(&setup, 1, Uuid::now_v7());
        setup
            .repository
            .register_issued(&invoice, 1, &action(invoice.id()))
            .await
            .unwrap();
        for statement in [
            "ALTER TABLE fiscal.issued_invoices DROP CONSTRAINT issued_invoices_status_check",
            "UPDATE fiscal.issued_invoices SET status = 'voided'",
        ] {
            sqlx::query(statement).execute(&pool).await.unwrap();
        }

        let mut found = setup
            .repository
            .find_by_id(setup.company_id, invoice.id())
            .await
            .unwrap()
            .unwrap();
        let listed = setup
            .repository
            .list(
                setup.company_id,
                &InvoiceFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(found.status(), Some(IssueStatus::Voided));
        assert_eq!(listed.items[0].status(), Some(IssueStatus::Voided));
        let issue = found.issue().unwrap();
        let (rule_id, version_id) = (issue.tax_rule_id, issue.tax_rule_version_id);
        assert!(
            found
                .retry(rule_id, version_id, 1, found.issued_on(), Utc::now(), None)
                .is_err()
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
                None,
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
                None,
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
                None,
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
                None,
            )
            .await
            .unwrap();
        let twin = received(setup.company_id, None);
        assert!(matches!(
            setup
                .repository
                .register_received(&twin, &[], &action(twin.id()), None)
                .await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "invoices_access_key_key"
        ));
        let other = Invoice::received(setup.company_id, received_data(2), None).unwrap();
        setup
            .repository
            .register_received(&other, &[], &action(other.id()), None)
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
            .register_received(&twin, &[], &action(twin.id()), None)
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
                        .next_number()
                        .unwrap();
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
                    .unwrap()
                    .with_rule_version(rule_id, 0);
                    match invoices
                        .register_issued(&invoice, number, &action(invoice.id()))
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
        assert_eq!(next, Some(9));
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
            .register_issued(&first, 1, &action(first.id()))
            .await
            .unwrap();

        let second = issued(&setup, 2, sale_id);
        let refused = setup
            .repository
            .register_issued(&second, 2, &action(second.id()))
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
            .register_issued(&second, 2, &action(second.id()))
            .await
            .unwrap();
        let next = PgFiscalProfileRepository::new(pool.clone())
            .find(setup.company_id)
            .await
            .unwrap()
            .unwrap()
            .next_number();
        assert_eq!(next, Some(3));
    }

    #[sqlx::test(migrations = false)]
    async fn a_rolled_back_registration_gives_its_number_back(pool: PgPool) {
        let setup = setup(&pool).await;
        let first = issued(&setup, 1, Uuid::now_v7());
        let twin_of_the_first = issued(&setup, 1, Uuid::now_v7());

        setup
            .repository
            .register_issued(&first, 1, &action(first.id()))
            .await
            .unwrap();
        let refused = setup
            .repository
            .register_issued(&twin_of_the_first, 2, &action(twin_of_the_first.id()))
            .await;

        assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
        let next = PgFiscalProfileRepository::new(pool.clone())
            .find(setup.company_id)
            .await
            .unwrap()
            .unwrap()
            .next_number();
        assert_eq!(next, Some(2));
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
                        issuer_document, issuer_name, issued_on, total, created_at, deleted_at,
                        environment)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, '11222333000181', 'X', CURRENT_DATE, 0,
                             now(), CASE WHEN $8 THEN now() END,
                             CASE WHEN $3 = 'issued' THEN 'homologation' END)",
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
        let raw =
            |direction: &'static str, number: &'static str, environment: Option<&'static str>| {
                let pool = pool.clone();
                async move {
                    sqlx::query(
                        "INSERT INTO fiscal.invoices
                       (id, company_id, direction, kind, number, series, issuer_document,
                        issuer_name, issued_on, total, created_at, environment)
                     VALUES ($1, $2, $3, 'other', $4, '1', '11222333000181', 'X', CURRENT_DATE,
                             0, now(), $5)",
                    )
                    .bind(Uuid::now_v7())
                    .bind(company)
                    .bind(direction)
                    .bind(number)
                    .bind(environment)
                    .execute(&pool)
                    .await
                }
            };
        assert!(
            raw("received", "8", Some("homologation")).await.is_err(),
            "a received note has no environment"
        );
        assert!(raw("received", "9", None).await.is_ok());
        let issued_in = |environment: Option<&'static str>| {
            let pool = pool.clone();
            async move {
                sqlx::query(
                    "INSERT INTO fiscal.invoices
                       (id, company_id, direction, kind, number, series, issuer_document,
                        issuer_name, issued_on, total, created_at, environment)
                     VALUES ($1, $2, 'issued', 'nfe', '1', '1', '11222333000181', 'X',
                             CURRENT_DATE, 0, now(), $3)",
                )
                .bind(Uuid::now_v7())
                .bind(company)
                .bind(environment)
                .execute(&pool)
                .await
            }
        };
        assert!(
            issued_in(None).await.is_err(),
            "an issued note has an environment"
        );
        assert!(
            issued_in(Some("production")).await.is_ok(),
            "the same series and number once in production"
        );
        assert!(
            issued_in(Some("production")).await.is_err(),
            "but only once in each environment"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_notes_processing_for_longer_than_asked(pool: PgPool) {
        let setup = setup(&pool).await;
        let invoice = issued(&setup, 1, Uuid::now_v7());
        setup
            .repository
            .register_issued(&invoice, 1, &action(invoice.id()))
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
                .register_issued(invoice, number, &action(invoice.id()))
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
                        .next_number()
                        .unwrap();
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
                    .unwrap()
                    .with_rule_version(rule_id, 0);
                    match invoices
                        .register_issued(&invoice, number, &action(invoice.id()))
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
        assert_eq!(next, Some(2));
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
            .register_issued(&first, 1, &action(first.id()))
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
            .register_issued(&second, 2, &action(second.id()))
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
            .register_issued(&second, 2, &action(second.id()))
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
            .register_issued(&rejected, 1, &action(rejected.id()))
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
            .register_issued(&active, 2, &action(active.id()))
            .await
            .unwrap();
        rejected
            .retry(
                setup.rule_id,
                setup.rule_id,
                0,
                date("2026-10-16"),
                Utc::now(),
                None,
            )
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
    async fn an_issue_without_the_rule_revision_it_read_is_refused_and_numbers_nothing(
        pool: PgPool,
    ) {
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
            environment: NfeEnvironment::Homologation,
            tax_rule_id: setup.rule_id,
            additional_info: None,
        })
        .unwrap();

        let refused = setup
            .repository
            .register_issued(&invoice, 1, &action(invoice.id()))
            .await;

        assert!(
            matches!(refused, Err(RepositoryError::Unexpected(_))),
            "{refused:?}"
        );
        let notes: i64 =
            sqlx::query_scalar("SELECT count(*) FROM fiscal.invoices WHERE company_id = $1")
                .bind(setup.company_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(notes, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_retry_without_the_rule_revision_it_read_is_refused(pool: PgPool) {
        let setup = setup(&pool).await;
        let mut rejected = issued(&setup, 1, Uuid::now_v7());
        setup
            .repository
            .register_issued(&rejected, 1, &action(rejected.id()))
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
        let stored = setup
            .repository
            .find_by_id(setup.company_id, rejected.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.rule_revision(), None);

        let refused = setup
            .repository
            .save(
                &stored,
                Some(IssueStatus::Rejected),
                &[],
                &action(stored.id()),
            )
            .await;

        assert!(
            matches!(refused, Err(RepositoryError::Unexpected(_))),
            "{refused:?}"
        );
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
        .unwrap()
        .with_rule_version(setup.rule_id, 0);

        setup
            .repository
            .register_issued(&invoice, 1, &action(invoice.id()))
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
}
