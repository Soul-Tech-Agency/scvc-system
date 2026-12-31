//! `finance.documents` and its versions, links and satellites (ADR 0016, Amendment 3).
use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::Document as PersonDocument;
use shared_kernel::{DomainError, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::competence;
use super::corrupt;
use super::payroll_records::{payroll_record_titles, restricted_documents};
use crate::application::repositories::traits::document_repository::{
    DocumentFilter, DocumentRepository, DocumentView, DuplicateMatch, DuplicateQuery,
    DuplicateReason, FiscalNote, Idempotency, IdempotencyCaller, KeyHolder, LinkView, LinkedNet,
    NewDocument, PurgeAction, RefundFile, RefundProof, Saved, SettlementBrief, SettlementDocuments,
    SettlementLabel, StoredIdempotency, TargetInfo, TargetLabel, TitleDocuments, Unlinked,
    Visibility,
};
use crate::application::repositories::traits::unit_of_work::HeldRefundProof;
use crate::application::usecases::withholding_competence::{CompetenceAudit, CompetenceTrigger};
use crate::enterprise::entities::document::{
    BoletoFields, Document, DocumentLink, DocumentRecord, DocumentVersion, FieldSource, Fields,
    InvoiceFields, LinkTarget, PaymentProofFields, ReceiptFields, Satellite, SignatureStatus,
    Supersession,
};
use crate::enterprise::value_objects::boleto_line::BoletoLine;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::competence_plan::PlanMode;
use crate::enterprise::value_objects::doc_type::{DocType, TargetKind};
use crate::enterprise::value_objects::document_media::DocumentMedia;
use crate::enterprise::value_objects::transaction_id::TransactionId;
use shared_kernel::Caller;
use shared_kernel::nfe::{AccessKey, ContentDigest};
use shared_kernel::storage::OriginalName;
use shared_kernel::text::normalize_for_search;

const UNIQUE_VIOLATION: &str = "23505";
const ACCESS_KEY_INDEX: &str = "document_invoices_access_key";
const SATELLITES: [&str; 4] = [
    "finance.document_invoices",
    "finance.document_boletos",
    "finance.document_payment_proofs",
    "finance.document_receipts",
];

fn bad(message: &str) -> RepositoryError {
    corrupt(DomainError::Invalid {
        field: "document",
        message: message.to_string(),
    })
}

/// "No visible link" for one document `d` (H1): the predicate shared by the job's selection
/// and its re-check under the lock.
const NO_VISIBLE_LINK: &str = "NOT EXISTS (
    SELECT 1 FROM finance.document_visible_links v WHERE v.document_id = d.id)";

/// Retention ended (L5): the document date is on or before the kernel's
/// `purgeable_through(today)`, and the floor keeps a document edited back and then unlinked
/// for 30 days.
const RETENTION_ENDED: &str = "(d.doc_type = 'outro' OR (r.document_date <= $CUTOFF
    AND (r.last_unlinked_on IS NULL OR r.last_unlinked_on + 30 < $TODAY)))";

#[derive(sqlx::FromRow)]
struct DocumentRow {
    id: Uuid,
    company_id: Uuid,
    doc_type: String,
    refund: bool,
    description: Option<String>,
    version: i64,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    purged_at: Option<DateTime<Utc>>,
}

impl DocumentRow {
    fn into_document(self) -> Result<Document, RepositoryError> {
        Ok(Document::restore(DocumentRecord {
            id: self.id,
            company_id: self.company_id,
            doc_type: self.doc_type.parse::<DocType>().map_err(corrupt)?,
            refund: self.refund,
            description: self.description,
            version: self.version,
            created_by: self.created_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
            purged_at: self.purged_at,
        }))
    }
}

macro_rules! version_columns {
    () => {
        "id, company_id, document_id, number, media, content_type, size_bytes, sha256,
         uploaded_by, uploaded_at, original_name, captured_at, superseded_by, superseded_at,
         purged_at, objects_deleted_at"
    };
}

#[derive(sqlx::FromRow)]
struct VersionRow {
    id: Uuid,
    company_id: Uuid,
    document_id: Uuid,
    number: i16,
    media: String,
    content_type: String,
    size_bytes: i64,
    sha256: String,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    original_name: Option<String>,
    captured_at: Option<DateTime<Utc>>,
    superseded_by: Option<Uuid>,
    superseded_at: Option<DateTime<Utc>>,
    purged_at: Option<DateTime<Utc>>,
    objects_deleted_at: Option<DateTime<Utc>>,
}

impl VersionRow {
    fn into_version(self) -> Result<DocumentVersion, RepositoryError> {
        let media = DocumentMedia::from_stored(&self.media, &self.content_type)
            .ok_or_else(|| bad("O tipo do arquivo é inválido."))?;
        Ok(DocumentVersion {
            id: self.id,
            company_id: self.company_id,
            document_id: self.document_id,
            number: self.number,
            media,
            size_bytes: self.size_bytes,
            sha256: self.sha256,
            uploaded_by: self.uploaded_by,
            uploaded_at: self.uploaded_at,
            original_name: self.original_name.as_deref().and_then(OriginalName::new),
            captured_at: self.captured_at,
            superseded: self.superseded_by.zip(self.superseded_at).map(
                |(superseded_by, superseded_at)| Supersession {
                    superseded_by,
                    superseded_at,
                },
            ),
            purged_at: self.purged_at,
            objects_deleted_at: self.objects_deleted_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct LinkRow {
    id: Uuid,
    company_id: Uuid,
    document_id: Uuid,
    doc_type: String,
    target: String,
    title_id: Option<Uuid>,
    settlement_id: Option<Uuid>,
    card_bill_payment_id: Option<Uuid>,
    linked_by: Uuid,
    linked_at: DateTime<Utc>,
    unlinked_by: Option<Uuid>,
    unlinked_at: Option<DateTime<Utc>>,
}

impl LinkRow {
    fn into_link(self) -> Result<DocumentLink, RepositoryError> {
        let target = match (
            self.target.parse::<TargetKind>().map_err(corrupt)?,
            self.title_id,
            self.settlement_id,
            self.card_bill_payment_id,
        ) {
            (TargetKind::Title, Some(id), None, None) => LinkTarget::Title(id),
            (TargetKind::Settlement, None, Some(id), None) => LinkTarget::Settlement(id),
            (TargetKind::CardBillPayment, None, None, Some(id)) => LinkTarget::CardBillPayment(id),
            _ => return Err(bad("O vínculo é inválido.")),
        };
        Ok(DocumentLink {
            id: self.id,
            company_id: self.company_id,
            document_id: self.document_id,
            doc_type: self.doc_type.parse::<DocType>().map_err(corrupt)?,
            target,
            linked_by: self.linked_by,
            linked_at: self.linked_at,
            unlinked_by: self.unlinked_by,
            unlinked_at: self.unlinked_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct LinkViewRow {
    #[sqlx(flatten)]
    link: LinkRow,
    owner_title_id: Option<Uuid>,
    settlement_reversed: bool,
    proves_refund: bool,
    visible: bool,
    title_kind: String,
    title_description: String,
}

/// `l` is a link of a proof of a refund and `s` its settlement: it was reversed on this proof, or,
/// kept as a credit, a live return used the proof.
macro_rules! proves_refund {
    () => {
        "(s.deleted_at IS NOT NULL AND (
           NOT EXISTS (
             SELECT 1 FROM finance.partner_credits c
             WHERE c.settlement_id = s.id AND c.company_id = s.company_id)
           OR EXISTS (
             SELECT 1 FROM finance.partner_credits c
             JOIN finance.partner_credit_moves m
               ON m.partner_credit_id = c.id AND m.company_id = c.company_id
             WHERE c.settlement_id = s.id AND c.company_id = s.company_id
               AND m.reversed_at IS NULL AND l.document_id = ANY(m.document_ids))))"
    };
}

const LINK_VIEW_SELECT: &str = concat!(
    "SELECT l.id, l.company_id, l.document_id, l.doc_type, l.target,
        l.title_id, l.settlement_id, l.card_bill_payment_id, l.linked_by, l.linked_at,
        l.unlinked_by, l.unlinked_at, t.id AS owner_title_id,
        COALESCE(s.deleted_at, y.reversed_at) IS NOT NULL AS settlement_reversed,
        d.refund AND ",
    proves_refund!(),
    " AS proves_refund,
        (l.unlinked_at IS NULL AND d.purged_at IS NULL AND t.deleted_at IS NULL) AS visible,
        COALESCE(t.kind, 'payable') AS title_kind,
        COALESCE(t.description, x.description) AS title_description
     FROM finance.document_links l
     JOIN finance.documents d ON d.id = l.document_id AND d.company_id = l.company_id
     LEFT JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
     LEFT JOIN finance.titles t
       ON t.id = COALESCE(l.title_id, s.title_id) AND t.company_id = l.company_id
     LEFT JOIN finance.card_bill_payments y
       ON y.id = l.card_bill_payment_id AND y.company_id = l.company_id
     LEFT JOIN finance.transactions x ON x.id = y.bank_transaction_id"
);

fn person(text: Option<String>) -> Result<Option<PersonDocument>, RepositoryError> {
    text.map(|text| PersonDocument::new(&text).map_err(corrupt))
        .transpose()
}

fn key(text: Option<String>) -> Result<Option<AccessKey>, RepositoryError> {
    text.map(|text| AccessKey::new(&text).map_err(corrupt))
        .transpose()
}

fn source(text: &str) -> Result<FieldSource, RepositoryError> {
    FieldSource::from_text(text).ok_or_else(|| bad("A origem dos campos é inválida."))
}

#[derive(sqlx::FromRow)]
struct InvoiceRow {
    document_id: Uuid,
    source: String,
    access_key: Option<String>,
    number: Option<String>,
    series: Option<String>,
    issuer_document: Option<String>,
    issuer_name: Option<String>,
    recipient_document: Option<String>,
    issued_on: Option<NaiveDate>,
    total: Option<i64>,
    fiscal_invoice_id: Option<Uuid>,
    signature: Option<String>,
    content_digest: Option<String>,
}

#[derive(sqlx::FromRow)]
struct BoletoRow {
    document_id: Uuid,
    source: String,
    digitable_line: Option<String>,
    due_on: Option<NaiveDate>,
    amount: Option<i64>,
    beneficiary_name: Option<String>,
    beneficiary_document: Option<String>,
}

#[derive(sqlx::FromRow)]
struct ProofRow {
    document_id: Uuid,
    source: String,
    paid_on: Option<NaiveDate>,
    amount: Option<i64>,
    bank: Option<String>,
    transaction_id: Option<String>,
}

#[derive(sqlx::FromRow)]
struct ReceiptRow {
    document_id: Uuid,
    source: String,
    issued_on: Option<NaiveDate>,
    amount: Option<i64>,
    establishment_name: Option<String>,
    establishment_document: Option<String>,
    nfce_access_key: Option<String>,
}

async fn satellites(
    conn: &mut PgConnection,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Satellite>, RepositoryError> {
    let mut found = HashMap::new();
    for row in sqlx::query_as::<_, InvoiceRow>(
        "SELECT document_id, source, access_key, number, series, issuer_document, issuer_name,
                recipient_document, issued_on, total, fiscal_invoice_id, signature, content_digest
         FROM finance.document_invoices WHERE company_id = $1 AND document_id = ANY($2)",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?
    {
        found.insert(
            row.document_id,
            Satellite {
                source: source(&row.source)?,
                fields: Fields::Invoice(InvoiceFields {
                    access_key: key(row.access_key)?,
                    number: row.number,
                    series: row.series,
                    issuer_document: person(row.issuer_document)?,
                    issuer_name: row.issuer_name,
                    recipient_document: person(row.recipient_document)?,
                    issued_on: row.issued_on,
                    total: row.total,
                    fiscal_invoice_id: row.fiscal_invoice_id,
                    signature: row
                        .signature
                        .as_deref()
                        .map(|text| {
                            SignatureStatus::from_text(text)
                                .ok_or_else(|| bad("A assinatura é inválida."))
                        })
                        .transpose()?,
                    content_digest: row.content_digest,
                }),
            },
        );
    }
    for row in sqlx::query_as::<_, BoletoRow>(
        "SELECT document_id, source, digitable_line, due_on, amount, beneficiary_name,
                beneficiary_document
         FROM finance.document_boletos WHERE company_id = $1 AND document_id = ANY($2)",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?
    {
        found.insert(
            row.document_id,
            Satellite {
                source: source(&row.source)?,
                fields: Fields::Boleto(BoletoFields {
                    digitable_line: row
                        .digitable_line
                        .map(|line| BoletoLine::new(&line).map_err(corrupt))
                        .transpose()?,
                    due_on: row.due_on,
                    amount: row.amount,
                    beneficiary_name: row.beneficiary_name,
                    beneficiary_document: person(row.beneficiary_document)?,
                }),
            },
        );
    }
    for row in sqlx::query_as::<_, ProofRow>(
        "SELECT document_id, source, paid_on, amount, bank, transaction_id
         FROM finance.document_payment_proofs WHERE company_id = $1 AND document_id = ANY($2)",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?
    {
        found.insert(
            row.document_id,
            Satellite {
                source: source(&row.source)?,
                fields: Fields::PaymentProof(PaymentProofFields {
                    paid_on: row.paid_on,
                    amount: row.amount,
                    bank: row.bank,
                    transaction_id: row
                        .transaction_id
                        .map(|id| TransactionId::new(&id).map_err(corrupt))
                        .transpose()?,
                }),
            },
        );
    }
    for row in sqlx::query_as::<_, ReceiptRow>(
        "SELECT document_id, source, issued_on, amount, establishment_name,
                establishment_document, nfce_access_key
         FROM finance.document_receipts WHERE company_id = $1 AND document_id = ANY($2)",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?
    {
        found.insert(
            row.document_id,
            Satellite {
                source: source(&row.source)?,
                fields: Fields::Receipt(ReceiptFields {
                    issued_on: row.issued_on,
                    amount: row.amount,
                    establishment_name: row.establishment_name,
                    establishment_document: person(row.establishment_document)?,
                    nfce_access_key: key(row.nfce_access_key)?,
                }),
            },
        );
    }
    Ok(found)
}

/// The description's search form (AC-53), normalized like the original name.
fn description_search(document: &Document) -> Option<String> {
    document
        .description()
        .map(|text| normalize_for_search(&text.replace(['.', '_', '-'], " ")))
        .filter(|text| !text.is_empty())
        .or_else(|| document.description().map(|_| " ".to_string()))
}

fn person_text(document: &Option<PersonDocument>) -> Option<&str> {
    document.as_ref().map(PersonDocument::as_str)
}

/// The satellite of `document`, replacing any earlier row (a unique key violation surfaces as
/// the error the caller maps to `KeyTaken`).
async fn write_satellite(
    conn: &mut PgConnection,
    document: &Document,
    satellite: Option<&Satellite>,
) -> Result<(), sqlx::Error> {
    for table in SATELLITES {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE company_id = $1 AND document_id = $2"
        )))
        .bind(document.company_id())
        .bind(document.id())
        .execute(&mut *conn)
        .await?;
    }
    let Some(satellite) = satellite else {
        return Ok(());
    };
    let (id, company_id, doc_type, origin) = (
        document.id(),
        document.company_id(),
        document.doc_type().as_str(),
        satellite.source.as_str(),
    );
    match &satellite.fields {
        Fields::Invoice(fields) => {
            sqlx::query(
                "INSERT INTO finance.document_invoices
                   (document_id, company_id, doc_type, source, access_key, number, series,
                    issuer_document, issuer_name, recipient_document, issued_on, total,
                    fiscal_invoice_id, signature, content_digest)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
            )
            .bind(id)
            .bind(company_id)
            .bind(doc_type)
            .bind(origin)
            .bind(fields.access_key.as_ref().map(AccessKey::as_str))
            .bind(&fields.number)
            .bind(&fields.series)
            .bind(person_text(&fields.issuer_document))
            .bind(&fields.issuer_name)
            .bind(person_text(&fields.recipient_document))
            .bind(fields.issued_on)
            .bind(fields.total)
            .bind(fields.fiscal_invoice_id)
            .bind(fields.signature.map(SignatureStatus::as_str))
            .bind(&fields.content_digest)
            .execute(&mut *conn)
            .await?;
            if fields.access_key.is_some() && fields.fiscal_invoice_id.is_none() {
                sqlx::query(
                    "UPDATE finance.document_invoices i SET fiscal_invoice_id = (
                       SELECT fn.invoice_id FROM finance.fiscal_notes fn
                       WHERE fn.company_id = i.company_id AND fn.access_key = i.access_key
                         AND fn.status = 'active'
                       ORDER BY fn.updated_at DESC, fn.invoice_id LIMIT 1)
                     WHERE i.company_id = $1 AND i.document_id = $2",
                )
                .bind(company_id)
                .bind(id)
                .execute(&mut *conn)
                .await?;
            }
        }
        Fields::Boleto(fields) => {
            sqlx::query(
                "INSERT INTO finance.document_boletos
                   (document_id, company_id, doc_type, source, digitable_line, due_on, amount,
                    beneficiary_name, beneficiary_document)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(id)
            .bind(company_id)
            .bind(doc_type)
            .bind(origin)
            .bind(fields.digitable_line.as_ref().map(BoletoLine::as_str))
            .bind(fields.due_on)
            .bind(fields.amount)
            .bind(&fields.beneficiary_name)
            .bind(person_text(&fields.beneficiary_document))
            .execute(&mut *conn)
            .await?;
        }
        Fields::PaymentProof(fields) => {
            sqlx::query(
                "INSERT INTO finance.document_payment_proofs
                   (document_id, company_id, doc_type, source, paid_on, amount, bank,
                    transaction_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(id)
            .bind(company_id)
            .bind(doc_type)
            .bind(origin)
            .bind(fields.paid_on)
            .bind(fields.amount)
            .bind(&fields.bank)
            .bind(fields.transaction_id.as_ref().map(TransactionId::as_str))
            .execute(&mut *conn)
            .await?;
        }
        Fields::Receipt(fields) => {
            sqlx::query(
                "INSERT INTO finance.document_receipts
                   (document_id, company_id, doc_type, source, issued_on, amount,
                    establishment_name, establishment_document, nfce_access_key)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(id)
            .bind(company_id)
            .bind(doc_type)
            .bind(origin)
            .bind(fields.issued_on)
            .bind(fields.amount)
            .bind(&fields.establishment_name)
            .bind(person_text(&fields.establishment_document))
            .bind(fields.nfce_access_key.as_ref().map(AccessKey::as_str))
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

fn key_taken(error: &sqlx::Error) -> bool {
    error.as_database_error().is_some_and(|database| {
        database.code().as_deref() == Some(UNIQUE_VIOLATION)
            && database.constraint() == Some(ACCESS_KEY_INDEX)
    })
}

async fn insert_version(
    conn: &mut PgConnection,
    version: &DocumentVersion,
) -> Result<(), RepositoryError> {
    let original_name = version.original_name.as_ref();
    sqlx::query(
        "INSERT INTO finance.document_versions
           (id, company_id, document_id, number, media, content_type, size_bytes, sha256,
            uploaded_by, uploaded_at, original_name, original_name_search, captured_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(version.id)
    .bind(version.company_id)
    .bind(version.document_id)
    .bind(version.number)
    .bind(version.media.as_str())
    .bind(version.media.mime())
    .bind(version.size_bytes)
    .bind(&version.sha256)
    .bind(version.uploaded_by)
    .bind(version.uploaded_at)
    .bind(original_name.map(OriginalName::as_str))
    .bind(original_name.map(OriginalName::search_text))
    .bind(version.captured_at)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_links(
    conn: &mut PgConnection,
    links: &[DocumentLink],
) -> Result<(), RepositoryError> {
    for link in links {
        sqlx::query(
            "INSERT INTO finance.document_links
               (id, company_id, document_id, doc_type, target, title_id, settlement_id,
                card_bill_payment_id, linked_by, linked_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(link.id)
        .bind(link.company_id)
        .bind(link.document_id)
        .bind(link.doc_type.as_str())
        .bind(link.target.kind().as_str())
        .bind(link.target.title_id())
        .bind(link.target.settlement_id())
        .bind(link.target.card_bill_payment_id())
        .bind(link.linked_by)
        .bind(link.linked_at)
        .execute(&mut *conn)
        .await
        .map_err(super::write_error)?;
    }
    Ok(())
}

async fn lock_version(conn: &mut PgConnection, version_id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('finance-version:' || $1::text, 0))",
    )
    .bind(version_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// ADR 0018 DBA M6: the attach and the `FiscalNoteChanged` subscriber serialize per key.
async fn lock_access_key(
    conn: &mut PgConnection,
    company_id: Uuid,
    access_key: &str,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('finance-nfe:' || $1::text || ':' || $2, 0))",
    )
    .bind(company_id)
    .bind(access_key)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn incoming_of(
    satellite: Option<&Satellite>,
    version: Option<&DocumentVersion>,
) -> competence::Incoming {
    let mut incoming = competence::Incoming::default();
    if let Some(Satellite {
        fields: Fields::Invoice(fields),
        ..
    }) = satellite
    {
        incoming.keys.extend(
            fields
                .access_key
                .as_ref()
                .map(|key| key.as_str().to_string()),
        );
        incoming.issued_on.extend(fields.issued_on);
    }
    if let Some(name) = version.and_then(|version| version.original_name.as_ref()) {
        incoming.names.push(name.as_str().to_string());
    }
    incoming
}

/// The stored key, issue date, and current file name of a document (a link reaches new
/// purchases with them; Delta 4 §1).
async fn stored_incoming(
    conn: &mut PgConnection,
    company_id: Uuid,
    document_id: Uuid,
) -> Result<competence::Incoming, RepositoryError> {
    let rows: Vec<(Option<String>, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
        "SELECT di.access_key, di.issued_on, v.original_name
         FROM finance.documents d
         LEFT JOIN finance.document_invoices di ON di.document_id = d.id
         LEFT JOIN finance.document_versions v
           ON v.document_id = d.id AND v.superseded_at IS NULL AND v.purged_at IS NULL
         WHERE d.company_id = $1 AND d.id = $2",
    )
    .bind(company_id)
    .bind(document_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut incoming = competence::Incoming::default();
    for (key, issued_on, name) in rows {
        incoming.keys.extend(key);
        incoming.issued_on.extend(issued_on);
        incoming.names.extend(name);
    }
    Ok(incoming)
}

async fn is_invoice(
    conn: &mut PgConnection,
    company_id: Uuid,
    document_id: Uuid,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar::<_, String>(
        "SELECT doc_type FROM finance.documents WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(document_id)
    .fetch_optional(&mut *conn)
    .await?
    .is_some_and(|doc_type| doc_type == DocType::NotaFiscal.as_str()))
}

async fn target_title_ids(
    conn: &mut PgConnection,
    company_id: Uuid,
    targets: &[LinkTarget],
) -> Result<Vec<Uuid>, RepositoryError> {
    let title_ids: Vec<Uuid> = targets.iter().filter_map(|t| t.title_id()).collect();
    let settlement_ids: Vec<Uuid> = targets.iter().filter_map(|t| t.settlement_id()).collect();
    competence::titles_of_targets(conn, company_id, &title_ids, &settlement_ids).await
}

fn audit_of(actions: &[ActionPerformed], company_id: Uuid) -> CompetenceAudit {
    actions
        .first()
        .and_then(|action| CompetenceAudit::from_action(action, CompetenceTrigger::Document))
        .unwrap_or(CompetenceAudit {
            caller: Caller::system(None),
            company_id,
            assistant_connection_id: None,
            trigger: CompetenceTrigger::Document,
            run_id: None,
            forced: false,
            replay: false,
            requested_by: None,
        })
}

/// ADR 0028 Delta 2 §3, Delta 3 §1, Delta 4 §1: the documents write's competence step. Lock 1
/// (shared, try) is taken only when the pre-read finds a purchase payable; the purchases are
/// read again after the document row lock. Without lock 1, they go stale.
enum Step {
    Off,
    Stale(Vec<Uuid>),
    Live(competence::Live),
}

impl Step {
    async fn lock(
        conn: &mut PgConnection,
        company_id: Uuid,
        held: bool,
        purchases: &[Uuid],
        incoming: &competence::Incoming,
        titles: &[Uuid],
    ) -> Result<Self, RepositoryError> {
        if purchases.is_empty() {
            if !titles.is_empty() {
                lock_title_ids(conn, company_id, titles).await?;
            }
            return Ok(Self::Off);
        }
        if !held {
            if !titles.is_empty() {
                lock_title_ids(conn, company_id, titles).await?;
            }
            return Ok(Self::Stale(purchases.to_vec()));
        }
        Ok(Self::Live(
            competence::Live::lock(conn, company_id, purchases, incoming, titles).await?,
        ))
    }

    async fn finish(
        self,
        conn: &mut PgConnection,
        company_id: Uuid,
        audit: &CompetenceAudit,
        late: &[Uuid],
    ) -> Result<(), RepositoryError> {
        match self {
            Self::Off => {
                competence::enqueue_stale(conn, &audit.caller, company_id, late, "document", false)
                    .await
            }
            Self::Stale(mut purchases) => {
                purchases.extend_from_slice(late);
                competence::enqueue_stale(
                    conn,
                    &audit.caller,
                    company_id,
                    &purchases,
                    "document",
                    false,
                )
                .await
            }
            Self::Live(live) => {
                live.finish(conn, audit, PlanMode::Live, None, late, today())
                    .await
            }
        }
    }
}

async fn lock_title_ids(
    conn: &mut PgConnection,
    company_id: Uuid,
    title_ids: &[Uuid],
) -> Result<(), RepositoryError> {
    sqlx::query(
        "SELECT id FROM finance.titles WHERE company_id = $1 AND id = ANY($2) ORDER BY id FOR UPDATE",
    )
    .bind(company_id)
    .bind(title_ids)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct TargetRow {
    id: Uuid,
    title_id: Option<Uuid>,
    partner_id: Option<Uuid>,
    payroll: bool,
    reversed: bool,
    offset: bool,
    visible_links: i64,
    #[sqlx(default)]
    has_refund: bool,
    #[sqlx(default)]
    credited: bool,
}

/// Whether the inter-company payment `pay` follows the payroll rule (ADR 0053 D10): by its mark,
/// when it has none, when the title it paid is a payroll one now, or when that title or its company
/// was purged.
macro_rules! is_payroll_payment {
    () => {
        "(pay.payroll IS NOT FALSE
          OR NOT EXISTS (SELECT 1 FROM finance.settlements ps
                         WHERE ps.id = pay.settlement_id AND ps.company_id = pay.expense_company_id)
          OR EXISTS (SELECT 1 FROM finance.settlements ps
                     JOIN finance.payroll_titles pp
                       ON pp.title_id = ps.title_id AND pp.company_id = ps.company_id
                     WHERE ps.id = pay.settlement_id AND ps.company_id = pay.expense_company_id))"
    };
}

/// Whether the bill `$bill` of the company $1 ever had a purchase of a payroll title or of the title
/// of a payroll payment or refund between companies, a charge of a payroll category, a refund of one
/// of them, or what another company paid or was refunded of a payroll title (ADR 0053 D5). Needs the
/// CTEs of `payroll_record_titles!`.
macro_rules! bill_has_payroll {
    ($bill:literal) => {
        concat!(
            "(EXISTS (SELECT 1 FROM finance.card_installments i
                     JOIN finance.card_entries e ON e.id = i.entry_id
                     JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'settlement'
                     JOIN finance.settlements s ON s.id = x.origin_id AND s.company_id = $1
                     JOIN payroll_record_titles p ON p.title_id = s.title_id
                     WHERE i.company_id = $1 AND i.bill_id = ",
            $bill,
            ")
             OR EXISTS (SELECT 1 FROM finance.card_installments i
                     JOIN finance.card_entries e ON e.id = i.entry_id
                     JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'card_refund'
                     JOIN finance.expense_refunds r
                       ON r.id = x.origin_id AND r.company_id = $1 AND r.origin = 'settlement'
                     JOIN finance.settlements s ON s.id = r.origin_id AND s.company_id = $1
                     JOIN payroll_record_titles p ON p.title_id = s.title_id
                     WHERE i.company_id = $1 AND i.bill_id = ",
            $bill,
            ")
             OR EXISTS (SELECT 1 FROM finance.card_installments i
                     JOIN finance.card_entries e ON e.id = i.entry_id
                     JOIN finance.transactions x
                       ON x.id = e.transaction_id AND x.origin IN ('manual', 'card_refund')
                     LEFT JOIN finance.expense_refunds r
                       ON x.origin = 'card_refund' AND r.id = x.origin_id AND r.company_id = $1
                     LEFT JOIN finance.transactions charge
                       ON r.origin = 'transaction' AND charge.id = r.origin_id
                      AND charge.company_id = $1
                     JOIN finance.categories c
                       ON c.id = COALESCE(x.category_id, charge.category_id,
                                          CASE WHEN r.origin = 'category' THEN r.origin_id END)
                      AND c.company_id = $1 AND c.is_payroll
                     WHERE i.company_id = $1 AND i.bill_id = ",
            $bill,
            ")
             OR EXISTS (SELECT 1 FROM finance.card_installments i
                     JOIN finance.card_entries e ON e.id = i.entry_id
                     JOIN finance.transactions x ON x.id = e.transaction_id AND x.origin = 'intercompany'
                     JOIN finance.intercompany_payments pay
                       ON pay.id = x.origin_id AND pay.account_company_id = $1
                     WHERE i.company_id = $1 AND ",
            is_payroll_payment!(),
            " AND i.bill_id = ",
            $bill,
            "))"
        )
    };
}
pub(super) use {bill_has_payroll, is_payroll_payment};

async fn target_rows(
    conn: &mut PgConnection,
    company_id: Uuid,
    targets: &[LinkTarget],
) -> Result<Vec<TargetInfo>, RepositoryError> {
    let title_ids: Vec<Uuid> = targets.iter().filter_map(|t| t.title_id()).collect();
    let settlement_ids: Vec<Uuid> = targets.iter().filter_map(|t| t.settlement_id()).collect();
    let mut found = Vec::new();
    if !title_ids.is_empty() {
        for row in sqlx::query_as::<_, TargetRow>(
            concat!("WITH ", payroll_record_titles!(), "
             SELECT t.id, t.id AS title_id, t.partner_id,
                    EXISTS (SELECT 1 FROM payroll_record_titles p WHERE p.title_id = t.id) AS payroll,
                    false AS reversed, false AS offset,
                    (SELECT count(*) FROM finance.document_links l
                     JOIN finance.documents d ON d.id = l.document_id AND d.purged_at IS NULL
                     WHERE l.title_id = t.id AND l.unlinked_at IS NULL) AS visible_links
             FROM finance.titles t
             WHERE t.company_id = $1 AND t.id = ANY($2) AND t.deleted_at IS NULL"),
        )
        .bind(company_id)
        .bind(&title_ids)
        .fetch_all(&mut *conn)
        .await?
        {
            found.push(TargetInfo {
                target: LinkTarget::Title(row.id),
                title_id: row.title_id,
                partner_id: row.partner_id,
                payroll: row.payroll,
                settlement_reversed: row.reversed,
                settlement_offset: row.offset,
                visible_links: row.visible_links,
                has_refund: row.has_refund,
                credited: row.credited,
            });
        }
    }
    if !settlement_ids.is_empty() {
        for row in sqlx::query_as::<_, TargetRow>(
            concat!("WITH ", payroll_record_titles!(), "
             SELECT s.id, s.title_id, t.partner_id,
                    EXISTS (SELECT 1 FROM payroll_record_titles p WHERE p.title_id = t.id) AS payroll,
                    s.deleted_at IS NOT NULL AS reversed, s.kind = 'offset' AS offset,
                    (SELECT count(*) FROM finance.document_links l
                     JOIN finance.documents d ON d.id = l.document_id AND d.purged_at IS NULL
                     WHERE l.settlement_id = s.id AND l.unlinked_at IS NULL) AS visible_links,
                    EXISTS (SELECT 1 FROM finance.document_links l
                     JOIN finance.documents d
                       ON d.id = l.document_id AND d.purged_at IS NULL AND d.refund
                     WHERE l.settlement_id = s.id AND l.unlinked_at IS NULL) AS has_refund,
                    EXISTS (SELECT 1 FROM finance.partner_credits c
                     WHERE c.settlement_id = s.id AND c.company_id = s.company_id) AS credited
             FROM finance.settlements s
             JOIN finance.titles t ON t.id = s.title_id AND t.company_id = s.company_id
             WHERE s.company_id = $1 AND s.id = ANY($2) AND t.deleted_at IS NULL"),
        )
        .bind(company_id)
        .bind(&settlement_ids)
        .fetch_all(&mut *conn)
        .await?
        {
            found.push(TargetInfo {
                target: LinkTarget::Settlement(row.id),
                title_id: row.title_id,
                partner_id: row.partner_id,
                payroll: row.payroll,
                settlement_reversed: row.reversed,
                settlement_offset: row.offset,
                visible_links: row.visible_links,
                has_refund: row.has_refund,
                credited: row.credited,
            });
        }
    }
    let payment_ids: Vec<Uuid> = targets
        .iter()
        .filter_map(|t| t.card_bill_payment_id())
        .collect();
    if !payment_ids.is_empty() {
        for row in sqlx::query_as::<_, TargetRow>(concat!(
            "WITH ",
            payroll_record_titles!(),
            " SELECT y.id, NULL::uuid AS title_id, NULL::uuid AS partner_id, ",
            bill_has_payroll!("y.bill_id"),
            " AS payroll,
                    y.reversed_at IS NOT NULL AS reversed, false AS offset,
                    (SELECT count(*) FROM finance.document_links l
                     JOIN finance.documents d ON d.id = l.document_id AND d.purged_at IS NULL
                     WHERE l.card_bill_payment_id = y.id AND l.unlinked_at IS NULL)
                      AS visible_links
             FROM finance.card_bill_payments y
             WHERE y.company_id = $1 AND y.id = ANY($2)"
        ))
        .bind(company_id)
        .bind(&payment_ids)
        .fetch_all(&mut *conn)
        .await?
        {
            found.push(TargetInfo {
                target: LinkTarget::CardBillPayment(row.id),
                title_id: row.title_id,
                partner_id: row.partner_id,
                payroll: row.payroll,
                settlement_reversed: row.reversed,
                settlement_offset: row.offset,
                visible_links: row.visible_links,
                has_refund: row.has_refund,
                credited: row.credited,
            });
        }
    }
    Ok(found)
}

/// Holds the bills' payments among the targets, so none is undone while a document enters.
async fn hold_payments(
    conn: &mut PgConnection,
    company_id: Uuid,
    targets: &[LinkTarget],
) -> Result<(), RepositoryError> {
    let ids: Vec<Uuid> = targets
        .iter()
        .filter_map(|t| t.card_bill_payment_id())
        .collect();
    if !ids.is_empty() {
        sqlx::query(
            "SELECT id FROM finance.card_bill_payments
             WHERE company_id = $1 AND id = ANY($2) ORDER BY id FOR SHARE",
        )
        .bind(company_id)
        .bind(&ids)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Re-checks the targets inside the saving transaction, after the title locks.
async fn recheck_targets(
    conn: &mut PgConnection,
    company_id: Uuid,
    targets: &[LinkTarget],
    document_id: Option<Uuid>,
    refund: bool,
) -> Result<Option<Saved>, RepositoryError> {
    hold_payments(conn, company_id, targets).await?;
    let infos = target_rows(conn, company_id, targets).await?;
    for target in targets {
        let Some(info) = infos.iter().find(|info| info.target == *target) else {
            return Ok(Some(Saved::TargetGone(*target)));
        };
        if info.settlement_reversed && !(refund && info.credited) {
            return Ok(Some(Saved::SettlementReversed(*target)));
        }
        if info.is_full(refund) {
            return Ok(Some(Saved::LimitReached(*target)));
        }
        if let Some(document_id) = document_id {
            let linked: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM finance.document_links
                 WHERE company_id = $1 AND document_id = $2 AND unlinked_at IS NULL
                   AND title_id IS NOT DISTINCT FROM $3 AND settlement_id IS NOT DISTINCT FROM $4
                   AND card_bill_payment_id IS NOT DISTINCT FROM $5)",
            )
            .bind(company_id)
            .bind(document_id)
            .bind(target.title_id())
            .bind(target.settlement_id())
            .bind(target.card_bill_payment_id())
            .fetch_one(&mut *conn)
            .await?;
            if linked {
                return Ok(Some(Saved::AlreadyLinked(*target)));
            }
        }
    }
    Ok(None)
}

async fn same_bytes_in(
    conn: &mut PgConnection,
    company_id: Uuid,
    sha256: &str,
    targets: &[LinkTarget],
    see_restricted: bool,
    hidden_partners: &[Uuid],
) -> Result<Option<Uuid>, RepositoryError> {
    let title_ids: Vec<Option<Uuid>> = targets.iter().map(|t| t.title_id()).collect();
    let settlement_ids: Vec<Option<Uuid>> = targets.iter().map(|t| t.settlement_id()).collect();
    let payment_ids: Vec<Option<Uuid>> = targets.iter().map(|t| t.card_bill_payment_id()).collect();
    Ok(sqlx::query_scalar(concat!(
        "WITH ",
        restricted_documents!("$6"),
        "
         SELECT v.document_id FROM finance.document_versions v
         JOIN finance.documents d ON d.id = v.document_id AND d.purged_at IS NULL
         WHERE v.company_id = $1 AND v.sha256 = $2
           AND v.superseded_at IS NULL AND v.purged_at IS NULL
           AND ($5 OR NOT EXISTS (
             SELECT 1 FROM restricted_documents r
             WHERE r.document_id = v.document_id))
           AND NOT EXISTS (
             SELECT 1 FROM unnest($3::uuid[], $4::uuid[], $7::uuid[])
               AS wanted(title_id, settlement_id, card_bill_payment_id)
             WHERE NOT EXISTS (
               SELECT 1 FROM finance.document_visible_links l
               JOIN finance.document_links k ON k.id = l.id
               WHERE l.document_id = v.document_id
                 AND l.title_id IS NOT DISTINCT FROM wanted.title_id
                 AND l.settlement_id IS NOT DISTINCT FROM wanted.settlement_id
                 AND k.card_bill_payment_id IS NOT DISTINCT FROM wanted.card_bill_payment_id))
         ORDER BY v.uploaded_at, v.document_id LIMIT 1"
    ))
    .bind(company_id)
    .bind(sha256)
    .bind(&title_ids)
    .bind(&settlement_ids)
    .bind(see_restricted)
    .bind(hidden_partners)
    .bind(&payment_ids)
    .fetch_optional(&mut *conn)
    .await?)
}

/// Inserts the idempotency row first (L10); a concurrent loser waits on the primary key and
/// reads the winner's result.
async fn claim_idempotency(
    conn: &mut PgConnection,
    idempotency: &Idempotency,
) -> Result<Option<StoredIdempotency>, RepositoryError> {
    let claimed: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO finance.document_idempotency
           (company_id, caller_kind, caller_id, key, request_hash, document_id, version_id,
            created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, now())
         ON CONFLICT (company_id, caller_kind, caller_id, key) DO NOTHING
         RETURNING key",
    )
    .bind(idempotency.company_id)
    .bind(idempotency.caller.kind())
    .bind(idempotency.caller.id())
    .bind(idempotency.key)
    .bind(&idempotency.request_hash)
    .bind(idempotency.document_id)
    .bind(idempotency.version_id)
    .fetch_optional(&mut *conn)
    .await?;
    if claimed.is_some() {
        return Ok(None);
    }
    stored_idempotency(
        conn,
        idempotency.company_id,
        idempotency.caller,
        idempotency.key,
    )
    .await
}

async fn stored_idempotency(
    conn: &mut PgConnection,
    company_id: Uuid,
    caller: IdempotencyCaller,
    key: Uuid,
) -> Result<Option<StoredIdempotency>, RepositoryError> {
    Ok(sqlx::query_as::<_, (String, Uuid, Uuid)>(
        "SELECT request_hash, document_id, version_id FROM finance.document_idempotency
         WHERE company_id = $1 AND caller_kind = $2 AND caller_id = $3 AND key = $4",
    )
    .bind(company_id)
    .bind(caller.kind())
    .bind(caller.id())
    .bind(key)
    .fetch_optional(&mut *conn)
    .await?
    .map(
        |(request_hash, document_id, version_id)| StoredIdempotency {
            request_hash,
            document_id,
            version_id,
        },
    ))
}

async fn locked_document(
    conn: &mut PgConnection,
    company_id: Uuid,
    document_id: Uuid,
    skip_locked: bool,
) -> Result<Option<Document>, RepositoryError> {
    let query = if skip_locked {
        "SELECT id, company_id, doc_type, refund, description, version, created_by, created_at,
                updated_at, purged_at
         FROM finance.documents WHERE company_id = $1 AND id = $2 AND purged_at IS NULL
         FOR UPDATE SKIP LOCKED"
    } else {
        "SELECT id, company_id, doc_type, refund, description, version, created_by, created_at,
                updated_at, purged_at
         FROM finance.documents WHERE company_id = $1 AND id = $2 FOR UPDATE"
    };
    sqlx::query_as::<_, DocumentRow>(query)
        .bind(company_id)
        .bind(document_id)
        .fetch_optional(&mut *conn)
        .await?
        .map(DocumentRow::into_document)
        .transpose()
}

async fn is_restricted(
    conn: &mut PgConnection,
    company_id: Uuid,
    document_id: Uuid,
) -> Result<bool, RepositoryError> {
    Ok(restricted_in(conn, company_id, &[document_id], &[])
        .await?
        .contains(&document_id))
}

/// Marks a locked document and its versions purged, clears the personal texts and deletes the
/// satellite (H2 step 3). The objects go after the commit.
async fn mark_purged(
    conn: &mut PgConnection,
    document: &Document,
) -> Result<Vec<DocumentVersion>, RepositoryError> {
    sqlx::query(
        "UPDATE finance.documents
         SET purged_at = now(), description = NULL, description_search = NULL, updated_at = now()
         WHERE company_id = $1 AND id = $2 AND purged_at IS NULL",
    )
    .bind(document.company_id())
    .bind(document.id())
    .execute(&mut *conn)
    .await?;
    let rows = sqlx::query_as::<_, VersionRow>(concat!(
        "UPDATE finance.document_versions
         SET purged_at = COALESCE(purged_at, now()), original_name = NULL, original_name_search = NULL
         WHERE company_id = $1 AND document_id = $2
         RETURNING ",
        version_columns!()
    ))
    .bind(document.company_id())
    .bind(document.id())
    .fetch_all(&mut *conn)
    .await?;
    write_satellite(conn, document, None).await?;
    rows.into_iter().map(VersionRow::into_version).collect()
}

/// The documents with everything their answers show (also read by the export).
pub(super) async fn views_in(
    conn: &mut PgConnection,
    company_id: Uuid,
    ids: &[Uuid],
    hidden_partners: &[Uuid],
) -> Result<Vec<DocumentView>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let documents = sqlx::query_as::<_, DocumentRow>(
        "SELECT id, company_id, doc_type, refund, description, version, created_by, created_at,
                updated_at, purged_at
         FROM finance.documents WHERE company_id = $1 AND id = ANY($2)
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut current: HashMap<Uuid, DocumentVersion> = HashMap::new();
    for row in sqlx::query_as::<_, VersionRow>(concat!(
        "SELECT ",
        version_columns!(),
        " FROM finance.document_versions
          WHERE company_id = $1 AND document_id = ANY($2) AND superseded_at IS NULL"
    ))
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?
    {
        let version = row.into_version()?;
        current.insert(version.document_id, version);
    }
    let previous: HashMap<Uuid, i64> = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT document_id, count(*) FROM finance.document_versions
         WHERE company_id = $1 AND document_id = ANY($2) AND superseded_at IS NOT NULL
         GROUP BY document_id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    let mut satellites = satellites(conn, company_id, ids).await?;
    let mut links: HashMap<Uuid, Vec<LinkView>> = HashMap::new();
    for row in sqlx::query_as::<_, LinkViewRow>(sqlx::AssertSqlSafe(format!(
        "{LINK_VIEW_SELECT} WHERE l.company_id = $1 AND l.document_id = ANY($2)
         ORDER BY l.linked_at, l.id"
    )))
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?
    {
        let view = LinkView {
            title_id: row.owner_title_id,
            settlement_reversed: row.settlement_reversed,
            proves_refund: row.proves_refund,
            visible: row.visible,
            title_kind: row.title_kind,
            title_description: row.title_description,
            link: row.link.into_link()?,
        };
        links.entry(view.link.document_id).or_default().push(view);
    }
    let restricted = restricted_in(conn, company_id, ids, hidden_partners).await?;
    let mut linked: HashMap<Uuid, LinkedNet> = HashMap::new();
    for (document_id, settlement_id, net) in sqlx::query_as::<_, (Uuid, Uuid, i64)>(
        "SELECT l.document_id, s.id, (s.amount + s.interest - s.discount)::bigint
         FROM finance.document_links l
         JOIN finance.documents d ON d.id = l.document_id AND NOT d.refund
         JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
         WHERE l.company_id = $1 AND l.document_id = ANY($2) AND l.unlinked_at IS NULL
           AND l.doc_type IN ('comprovante', 'recibo')
           AND s.deleted_at IS NULL AND s.kind IN ('payment', 'intercompany')
         ORDER BY s.settled_on, s.id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?
    {
        let entry = linked.entry(document_id).or_insert(LinkedNet {
            total: 0,
            settlements: Vec::new(),
        });
        entry.total += net;
        entry.settlements.push((settlement_id, net));
    }
    let mut views = Vec::with_capacity(documents.len());
    for row in documents {
        let document = row.into_document()?;
        let id = document.id();
        let Some(current) = current.remove(&id) else {
            return Err(bad("O documento não tem versão atual."));
        };
        views.push(DocumentView {
            current,
            satellite: satellites.remove(&id),
            links: links.remove(&id).unwrap_or_default(),
            previous_versions: previous.get(&id).copied().unwrap_or(0),
            restricted: restricted.contains(&id),
            linked_net: linked.remove(&id),
            document,
        });
    }
    Ok(views)
}

/// Every version of the documents, in order (the export).
pub(super) async fn versions_in(
    conn: &mut PgConnection,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<DocumentVersion>, RepositoryError> {
    sqlx::query_as::<_, VersionRow>(concat!(
        "SELECT ",
        version_columns!(),
        " FROM finance.document_versions WHERE company_id = $1 AND document_id = ANY($2)
          ORDER BY document_id, number"
    ))
    .bind(company_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(VersionRow::into_version)
    .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
struct ProjectionRow {
    direction: String,
    status: String,
    operation: Option<String>,
    operation_id: Option<Uuid>,
    title_id: Option<Uuid>,
    issued_on: Option<chrono::NaiveDate>,
}

pub struct PgDocumentRepository {
    pool: PgPool,
}

impl PgDocumentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// The proofs of a settlement's refund, each with whether its file is one of the payment's own.
async fn refund_files(
    conn: &mut PgConnection,
    company_id: Uuid,
    settlement_id: Uuid,
) -> Result<Vec<(RefundFile, bool)>, RepositoryError> {
    let rows: Vec<(Uuid, String, Option<i64>, bool)> = sqlx::query_as(
        "SELECT d.id, v.sha256, a.amount, EXISTS (
           SELECT 1 FROM finance.document_links o
           JOIN finance.documents p ON p.id = o.document_id AND NOT p.refund
           JOIN finance.document_versions w ON w.document_id = o.document_id
           WHERE o.company_id = $1 AND o.settlement_id = $2 AND w.sha256 = v.sha256)
         FROM finance.document_links l
         JOIN finance.documents d
           ON d.id = l.document_id AND d.refund AND d.purged_at IS NULL
         JOIN finance.document_versions v
           ON v.document_id = d.id AND v.superseded_at IS NULL AND v.purged_at IS NULL
         LEFT JOIN finance.document_payment_proofs a ON a.document_id = d.id
         WHERE l.company_id = $1 AND l.settlement_id = $2 AND l.unlinked_at IS NULL
         ORDER BY l.linked_at, l.id",
    )
    .bind(company_id)
    .bind(settlement_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(document_id, sha256, amount, of_the_payment)| {
            let file = RefundFile {
                document_id,
                sha256,
                amount,
            };
            (file, of_the_payment)
        })
        .collect())
}

/// The reversal's transaction: locks the proofs its use case read, then reads them again, in a
/// statement that sees what committed before the lock, and refuses when they changed. It never
/// waits for who is changing one (`NOWAIT`), so it can't deadlock.
pub(super) async fn hold_refund_proof(
    conn: &mut PgConnection,
    proof: &HeldRefundProof,
) -> Result<(), RepositoryError> {
    let ids: Vec<Uuid> = proof.files.iter().map(|file| file.document_id).collect();
    sqlx::query(
        "SELECT id FROM finance.documents WHERE company_id = $1 AND id = ANY($2)
         ORDER BY id FOR SHARE NOWAIT",
    )
    .bind(proof.company_id)
    .bind(&ids)
    .execute(&mut *conn)
    .await?;
    let now: Vec<RefundFile> = refund_files(conn, proof.company_id, proof.settlement_id)
        .await?
        .into_iter()
        .filter(|(_, of_the_payment)| !of_the_payment)
        .map(|(file, _)| file)
        .collect();
    if now.is_empty() || now != proof.files {
        return Err(super::conflict("document_links"));
    }
    Ok(())
}

/// Under the document's lock: a settlement was reversed, or a credit returned, on this proof.
async fn proves_a_refund(
    conn: &mut PgConnection,
    company_id: Uuid,
    document_id: Uuid,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(concat!(
        "SELECT EXISTS (
           SELECT 1 FROM finance.document_links l
           JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = l.company_id
           WHERE l.company_id = $1 AND l.document_id = $2 AND l.unlinked_at IS NULL
             AND ",
        proves_refund!(),
        ")"
    ))
    .bind(company_id)
    .bind(document_id)
    .fetch_one(&mut *conn)
    .await?)
}

#[async_trait]
impl DocumentRepository for PgDocumentRepository {
    async fn refund_proof(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<RefundProof, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let proofs = refund_files(&mut conn, company_id, settlement_id).await?;
        if proofs.is_empty() {
            return Ok(RefundProof::Missing);
        }
        let attached: Vec<RefundFile> = proofs
            .into_iter()
            .filter(|(_, of_the_payment)| !of_the_payment)
            .map(|(file, _)| file)
            .collect();
        Ok(if attached.is_empty() {
            RefundProof::OfThePayment
        } else {
            RefundProof::Attached(attached)
        })
    }

    async fn targets(
        &self,
        company_id: Uuid,
        targets: &[LinkTarget],
    ) -> Result<Vec<TargetInfo>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        target_rows(&mut conn, company_id, targets).await
    }

    async fn target_labels(
        &self,
        company_id: Uuid,
        targets: &[LinkTarget],
    ) -> Result<Vec<TargetLabel>, RepositoryError> {
        let title_ids: Vec<Uuid> = targets.iter().filter_map(|t| t.title_id()).collect();
        let settlement_ids: Vec<Uuid> = targets.iter().filter_map(|t| t.settlement_id()).collect();
        let mut labels = Vec::new();
        if !title_ids.is_empty() {
            for (id, kind, description) in sqlx::query_as::<_, (Uuid, String, String)>(
                "SELECT id, kind, description FROM finance.titles
                 WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
            )
            .bind(company_id)
            .bind(&title_ids)
            .fetch_all(&self.pool)
            .await?
            {
                labels.push(TargetLabel {
                    target: LinkTarget::Title(id),
                    title_kind: kind,
                    title_description: description,
                    settlement: None,
                });
            }
        }
        if !settlement_ids.is_empty() {
            for (id, kind, description, installment_number, net, settled_on) in
                sqlx::query_as::<_, (Uuid, String, String, i16, i64, NaiveDate)>(
                    "SELECT s.id, t.kind, t.description, s.installment_number,
                            (s.amount + s.interest - s.discount)::bigint, s.settled_on
                     FROM finance.settlements s
                     JOIN finance.titles t ON t.id = s.title_id AND t.company_id = s.company_id
                     WHERE s.company_id = $1 AND s.id = ANY($2) AND t.deleted_at IS NULL",
                )
                .bind(company_id)
                .bind(&settlement_ids)
                .fetch_all(&self.pool)
                .await?
            {
                labels.push(TargetLabel {
                    target: LinkTarget::Settlement(id),
                    title_kind: kind,
                    title_description: description,
                    settlement: Some(SettlementLabel {
                        installment_number,
                        net,
                        settled_on,
                    }),
                });
            }
        }
        Ok(labels)
    }

    async fn views(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        hidden_partners: &[Uuid],
    ) -> Result<Vec<DocumentView>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        views_in(&mut conn, company_id, ids, hidden_partners).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &DocumentFilter,
        visibility: Visibility,
        hidden_partners: &[Uuid],
        page: &PageRequest,
    ) -> Result<(Vec<Uuid>, i64), RepositoryError> {
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(concat!(
            "WITH ",
            restricted_documents!("$14"),
            "
             SELECT d.id, count(*) OVER ()
             FROM finance.documents d
             JOIN finance.document_versions v
               ON v.document_id = d.id AND v.company_id = d.company_id AND v.superseded_at IS NULL
             JOIN finance.document_retention r ON r.document_id = d.id
             WHERE d.company_id = $1 AND d.purged_at IS NULL
               AND EXISTS (
                 SELECT 1 FROM finance.document_visible_links l
                 WHERE l.document_id = d.id
                   AND ((l.target = 'title' AND $2)
                        OR (l.target IN ('settlement', 'card_bill_payment') AND $3))
                   AND ($6::uuid IS NULL OR l.owner_title_id = $6)
                   AND ($7::uuid IS NULL OR l.settlement_id = $7)
                   AND ($15::uuid IS NULL OR EXISTS (
                     SELECT 1 FROM finance.document_links k
                     WHERE k.id = l.id AND k.card_bill_payment_id = $15)))
               AND ($4 OR d.id NOT IN (SELECT document_id FROM restricted_documents))
               AND ($5::text IS NULL OR d.doc_type = $5)
               AND ($8::date IS NULL OR r.document_date >= $8)
               AND ($9::date IS NULL OR r.document_date <= $9)
               AND ($10::text IS NULL OR v.original_name_search LIKE '%' || $10 || '%'
                    OR d.description_search LIKE '%' || $10 || '%')
               AND ($11::boolean IS NULL OR (
                 EXISTS (
                   SELECT 1 FROM finance.document_versions o
                   JOIN finance.documents od ON od.id = o.document_id AND od.purged_at IS NULL
                   WHERE o.company_id = $1 AND o.sha256 = v.sha256 AND o.document_id <> d.id
                     AND o.superseded_at IS NULL AND o.purged_at IS NULL
                     AND ($4 OR o.document_id NOT IN (SELECT document_id FROM restricted_documents)))
                 OR EXISTS (
                   SELECT 1 FROM finance.document_payment_proofs p
                   JOIN finance.document_payment_proofs o
                     ON o.company_id = p.company_id AND o.transaction_id = p.transaction_id
                    AND o.document_id <> p.document_id
                   WHERE p.document_id = d.id AND p.transaction_id IS NOT NULL
                     AND ($4 OR o.document_id NOT IN (SELECT document_id FROM restricted_documents)))) = $11)
             ORDER BY d.created_at DESC, d.id DESC
             LIMIT $12 OFFSET $13"
        ))
        .bind(company_id)
        .bind(visibility.titles)
        .bind(visibility.settlements)
        .bind(visibility.payroll)
        .bind(filter.doc_type.map(|doc_type| doc_type.as_str()))
        .bind(filter.title_id)
        .bind(filter.settlement_id)
        .bind(filter.from)
        .bind(filter.to)
        .bind(filter.q.as_deref())
        .bind(filter.duplicate)
        .bind(page.limit())
        .bind(page.offset())
        .bind(hidden_partners)
        .bind(filter.card_bill_payment_id)
        .fetch_all(&self.pool)
        .await?;
        let total = rows.first().map_or(0, |(_, total)| *total);
        Ok((rows.into_iter().map(|(id, _)| id).collect(), total))
    }

    async fn of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT d.id FROM finance.documents d
             WHERE d.company_id = $1 AND d.purged_at IS NULL AND d.id IN (
               SELECT l.document_id FROM finance.document_links l
               WHERE l.company_id = $1 AND l.title_id = $2 AND l.unlinked_at IS NULL
               UNION
               SELECT l.document_id FROM finance.settlements s
               JOIN finance.document_links l ON l.settlement_id = s.id AND l.unlinked_at IS NULL
               WHERE s.company_id = $1 AND s.title_id = $2)
             ORDER BY d.created_at, d.id",
        )
        .bind(company_id)
        .bind(title_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn title_settlements(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<SettlementBrief>, RepositoryError> {
        Ok(
            sqlx::query_as::<_, (Uuid, Uuid, Option<Uuid>, bool, i64, NaiveDate)>(
                "SELECT id, title_id, offset_id, deleted_at IS NOT NULL,
                    (amount + interest - discount)::bigint, settled_on
             FROM finance.settlements WHERE company_id = $1 AND title_id = $2
             ORDER BY settled_on, created_at, id",
            )
            .bind(company_id)
            .bind(title_id)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(brief)
            .collect(),
        )
    }

    async fn settlement_brief(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<Option<SettlementBrief>, RepositoryError> {
        Ok(
            sqlx::query_as::<_, (Uuid, Uuid, Option<Uuid>, bool, i64, NaiveDate)>(
                "SELECT s.id, s.title_id, s.offset_id, s.deleted_at IS NOT NULL,
                    (s.amount + s.interest - s.discount)::bigint, s.settled_on
             FROM finance.settlements s
             JOIN finance.titles t ON t.id = s.title_id AND t.deleted_at IS NULL
             WHERE s.company_id = $1 AND s.id = $2",
            )
            .bind(company_id)
            .bind(settlement_id)
            .fetch_optional(&self.pool)
            .await?
            .map(brief),
        )
    }

    async fn of_settlement(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT d.id FROM finance.documents d
             JOIN finance.document_links l ON l.document_id = d.id AND l.unlinked_at IS NULL
             WHERE d.company_id = $1 AND d.purged_at IS NULL AND l.settlement_id = $2
             ORDER BY d.created_at, d.id",
        )
        .bind(company_id)
        .bind(settlement_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn duplicates(
        &self,
        company_id: Uuid,
        query: &DuplicateQuery,
    ) -> Result<Vec<DuplicateMatch>, RepositoryError> {
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT v.document_id, 'same_file' FROM finance.document_versions v
             JOIN finance.documents d ON d.id = v.document_id AND d.purged_at IS NULL
             WHERE $2::text IS NOT NULL AND v.company_id = $1 AND v.sha256 = $2
               AND v.superseded_at IS NULL AND v.purged_at IS NULL
               AND ($5::uuid IS NULL OR v.document_id <> $5)
             UNION ALL
             SELECT i.document_id, 'same_access_key' FROM finance.document_invoices i
             WHERE $3::text IS NOT NULL AND i.company_id = $1 AND i.access_key = $3
               AND ($5::uuid IS NULL OR i.document_id <> $5)
             UNION ALL
             SELECT p.document_id, 'same_transaction' FROM finance.document_payment_proofs p
             WHERE $4::text IS NOT NULL AND p.company_id = $1 AND p.transaction_id = $4
               AND ($5::uuid IS NULL OR p.document_id <> $5)",
        )
        .bind(company_id)
        .bind(query.sha256.as_deref())
        .bind(query.access_key.as_deref())
        .bind(query.transaction_id.as_deref())
        .bind(query.except)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(document_id, reason)| {
                let reason = match reason.as_str() {
                    "same_file" => DuplicateReason::SameFile,
                    "same_access_key" => DuplicateReason::SameAccessKey,
                    _ => DuplicateReason::SameTransaction,
                };
                Ok(DuplicateMatch {
                    document_id,
                    reason,
                })
            })
            .collect()
    }

    async fn same_bytes(
        &self,
        company_id: Uuid,
        sha256: &str,
        targets: &[LinkTarget],
        see_restricted: bool,
        hidden_partners: &[Uuid],
    ) -> Result<Option<Uuid>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        same_bytes_in(
            &mut conn,
            company_id,
            sha256,
            targets,
            see_restricted,
            hidden_partners,
        )
        .await
    }

    async fn by_access_key(
        &self,
        company_id: Uuid,
        access_key: &str,
        hidden_partners: &[Uuid],
    ) -> Result<Option<KeyHolder>, RepositoryError> {
        #[allow(clippy::type_complexity)]
        let row: Option<(
            Uuid,
            Option<String>,
            Option<String>,
            String,
            Option<String>,
            bool,
        )> = sqlx::query_as(concat!(
            "WITH ",
            restricted_documents!("$3"),
            "
                 SELECT i.document_id, i.signature, i.content_digest, v.sha256,
                        CASE WHEN v.media = 'xml' THEN v.sha256 END,
                        EXISTS (SELECT 1 FROM restricted_documents r
                                WHERE r.document_id = i.document_id)
                 FROM finance.document_invoices i
                 JOIN finance.documents d ON d.id = i.document_id AND d.purged_at IS NULL
                 JOIN finance.document_versions v
                   ON v.document_id = i.document_id AND v.superseded_at IS NULL
                 WHERE i.company_id = $1 AND i.access_key = $2"
        ))
        .bind(company_id)
        .bind(access_key)
        .bind(hidden_partners)
        .fetch_optional(&self.pool)
        .await?;
        row.map(
            |(document_id, signature, content_digest, sha256, xml_sha256, restricted)| {
                Ok(KeyHolder {
                    document_id,
                    restricted,
                    signature: signature
                        .as_deref()
                        .map(|text| {
                            SignatureStatus::from_text(text)
                                .ok_or_else(|| bad("A assinatura é inválida."))
                        })
                        .transpose()?,
                    content_digest: content_digest.as_deref().and_then(ContentDigest::parse),
                    sha256,
                    xml_sha256,
                })
            },
        )
        .transpose()
    }

    async fn version_saved(
        &self,
        company_id: Uuid,
        version_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        lock_version(&mut tx, version_id).await?;
        let saved: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finance.document_versions
             WHERE company_id = $1 AND id = $2)",
        )
        .bind(company_id)
        .bind(version_id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(saved)
    }

    async fn record(&self, actions: Vec<ActionPerformed>) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        for action in &actions {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn idempotency(
        &self,
        company_id: Uuid,
        caller: IdempotencyCaller,
        key: Uuid,
    ) -> Result<Option<StoredIdempotency>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        stored_idempotency(&mut conn, company_id, caller, key).await
    }

    async fn create(
        &self,
        new: &NewDocument,
        idempotency: Option<&Idempotency>,
        actions: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError> {
        let company_id = new.document.company_id();
        let targets: Vec<LinkTarget> = new.links.iter().map(|link| link.target).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        lock_version(&mut tx, new.version.id).await?;
        let titles = target_title_ids(&mut tx, company_id, &targets).await?;
        let purchases = if new.document.doc_type() == DocType::NotaFiscal {
            competence::purchases_behind_titles(&mut tx, company_id, &titles).await?
        } else {
            Vec::new()
        };
        let held =
            !purchases.is_empty() && competence::try_lock_shared(&mut tx, company_id).await?;
        if let Some(key) = new.satellite.as_ref().and_then(Satellite::access_key) {
            lock_access_key(&mut tx, company_id, key.as_str()).await?;
        }
        let step = Step::lock(
            &mut tx,
            company_id,
            held,
            &purchases,
            &incoming_of(new.satellite.as_ref(), Some(&new.version)),
            &titles,
        )
        .await?;
        if let Some(idempotency) = idempotency
            && let Some(stored) = claim_idempotency(&mut tx, idempotency).await?
        {
            return Ok(Saved::Replayed(stored));
        }
        if let Some(refused) = recheck_targets(
            &mut tx,
            company_id,
            &targets,
            None,
            new.document.is_refund(),
        )
        .await?
        {
            return Ok(refused);
        }
        if let Some(existing) = same_bytes_in(
            &mut tx,
            company_id,
            &new.version.sha256,
            &targets,
            new.see_restricted,
            &new.hidden_partners,
        )
        .await?
        {
            return Ok(Saved::SameBytes(existing));
        }
        let document = &new.document;
        sqlx::query(
            "INSERT INTO finance.documents
               (id, company_id, doc_type, description, version, created_by, created_at, updated_at,
                description_search, refund)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(document.id())
        .bind(company_id)
        .bind(document.doc_type().as_str())
        .bind(document.description())
        .bind(document.version())
        .bind(document.created_by())
        .bind(document.created_at())
        .bind(document.updated_at())
        .bind(description_search(document))
        .bind(document.is_refund())
        .execute(&mut *tx)
        .await?;
        insert_version(&mut tx, &new.version).await?;
        match write_satellite(&mut tx, document, new.satellite.as_ref()).await {
            Ok(()) => {}
            Err(error) if key_taken(&error) => return Ok(Saved::KeyTaken),
            Err(error) => return Err(error.into()),
        }
        insert_links(&mut tx, &new.links).await?;
        step.finish(&mut tx, company_id, &audit_of(&actions, company_id), &[])
            .await?;
        for action in &actions {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(Saved::Created)
    }

    async fn link(
        &self,
        company_id: Uuid,
        document_id: Uuid,
        links: &[DocumentLink],
        actions: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError> {
        let targets: Vec<LinkTarget> = links.iter().map(|link| link.target).collect();
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        let titles = target_title_ids(&mut tx, company_id, &targets).await?;
        let invoice = is_invoice(&mut tx, company_id, document_id).await?;
        let purchases = if invoice {
            competence::purchases_behind_titles(&mut tx, company_id, &titles).await?
        } else {
            Vec::new()
        };
        let held =
            !purchases.is_empty() && competence::try_lock_shared(&mut tx, company_id).await?;
        let refund = match locked_document(&mut tx, company_id, document_id, false).await? {
            Some(document) if !document.is_purged() => document.is_refund(),
            _ => return Ok(Saved::DocumentGone),
        };
        let incoming = if purchases.is_empty() {
            competence::Incoming::default()
        } else {
            stored_incoming(&mut tx, company_id, document_id).await?
        };
        let step = Step::lock(&mut tx, company_id, held, &purchases, &incoming, &titles).await?;
        if let Some(refused) =
            recheck_targets(&mut tx, company_id, &targets, Some(document_id), refund).await?
        {
            return Ok(refused);
        }
        insert_links(&mut tx, links).await?;
        step.finish(&mut tx, company_id, &audit_of(&actions, company_id), &[])
            .await?;
        for action in &actions {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(Saved::Created)
    }

    async fn unlink(
        &self,
        company_id: Uuid,
        document_id: Uuid,
        link_id: Uuid,
        unlinked_by: Uuid,
        unlinked_at: DateTime<Utc>,
        action: ActionPerformed,
        purge_action: &PurgeAction<'_>,
    ) -> Result<Option<Unlinked>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        let invoice = is_invoice(&mut tx, company_id, document_id).await?;
        let before = if invoice {
            competence::purchases_of_document(&mut tx, company_id, document_id).await?
        } else {
            Vec::new()
        };
        let held = !before.is_empty() && competence::try_lock_shared(&mut tx, company_id).await?;
        let Some(document) = locked_document(&mut tx, company_id, document_id, false).await? else {
            return Ok(None);
        };
        if document.is_purged() {
            return Ok(None);
        }
        let purchases = if invoice {
            competence::purchases_of_document(&mut tx, company_id, document_id).await?
        } else {
            Vec::new()
        };
        let (covered, late): (Vec<Uuid>, Vec<Uuid>) = if held {
            (purchases, Vec::new())
        } else {
            (Vec::new(), purchases)
        };
        let step = Step::lock(
            &mut tx,
            company_id,
            held,
            &covered,
            &competence::Incoming::default(),
            &[],
        )
        .await?;
        let updated = sqlx::query(concat!(
            "UPDATE finance.document_links l SET unlinked_by = $4, unlinked_at = $5
             WHERE l.company_id = $1 AND l.document_id = $2 AND l.id = $3 AND l.unlinked_at IS NULL
               AND NOT EXISTS (
                 SELECT 1 FROM finance.documents d
                 JOIN finance.settlements s ON s.id = l.settlement_id AND s.company_id = $1
                 WHERE d.id = l.document_id AND d.refund AND ",
            proves_refund!(),
            ")"
        ))
        .bind(company_id)
        .bind(document_id)
        .bind(link_id)
        .bind(unlinked_by)
        .bind(unlinked_at)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Ok(None);
        }
        step.finish(
            &mut tx,
            company_id,
            &audit_of(std::slice::from_ref(&action), company_id),
            &late,
        )
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        let remaining: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.document_visible_links WHERE document_id = $1",
        )
        .bind(document_id)
        .fetch_one(&mut *tx)
        .await?;
        let last_link = remaining == 0;
        let mut purged_versions = Vec::new();
        if last_link && !document.doc_type().is_retained() {
            let restricted = is_restricted(&mut tx, company_id, document_id).await?;
            purged_versions = mark_purged(&mut tx, &document).await?;
            outbox::enqueue(
                &mut tx,
                &purge_action(&document, &purged_versions, restricted),
                &[],
            )
            .await?;
        }
        tx.commit().await?;
        Ok(Some(Unlinked {
            last_link,
            purged_versions,
        }))
    }

    async fn update(
        &self,
        document: &Document,
        expected_version: i64,
        satellite: Option<&Satellite>,
        action: ActionPerformed,
    ) -> Result<Saved, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        let company_id = document.company_id();
        let invoice = document.doc_type() == DocType::NotaFiscal;
        let before = if invoice {
            competence::purchases_of_document(&mut tx, company_id, document.id()).await?
        } else {
            Vec::new()
        };
        let held = !before.is_empty() && competence::try_lock_shared(&mut tx, company_id).await?;
        if let Some(key) = satellite.and_then(Satellite::access_key) {
            lock_access_key(&mut tx, company_id, key.as_str()).await?;
        }
        let Some(current) =
            locked_document(&mut tx, document.company_id(), document.id(), false).await?
        else {
            return Ok(Saved::DocumentGone);
        };
        if current.is_purged() {
            return Ok(Saved::DocumentGone);
        }
        if current.version() != expected_version
            || (current.is_refund() && proves_a_refund(&mut tx, company_id, current.id()).await?)
        {
            return Ok(Saved::VersionChanged);
        }
        let purchases = if invoice {
            competence::purchases_of_document(&mut tx, company_id, document.id()).await?
        } else {
            Vec::new()
        };
        let (covered, late): (Vec<Uuid>, Vec<Uuid>) = if held {
            (purchases, Vec::new())
        } else {
            (Vec::new(), purchases)
        };
        let step = Step::lock(
            &mut tx,
            company_id,
            held,
            &covered,
            &incoming_of(satellite, None),
            &[],
        )
        .await?;
        sqlx::query(
            "UPDATE finance.documents
             SET description = $3, version = $4, updated_at = $5, description_search = $6
             WHERE company_id = $1 AND id = $2",
        )
        .bind(document.company_id())
        .bind(document.id())
        .bind(document.description())
        .bind(document.version())
        .bind(document.updated_at())
        .bind(description_search(document))
        .execute(&mut *tx)
        .await?;
        match write_satellite(&mut tx, document, satellite).await {
            Ok(()) => {}
            Err(error) if key_taken(&error) => return Ok(Saved::KeyTaken),
            Err(error) => return Err(error.into()),
        }
        step.finish(
            &mut tx,
            company_id,
            &audit_of(std::slice::from_ref(&action), company_id),
            &late,
        )
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(Saved::Created)
    }

    async fn replace(
        &self,
        document: &Document,
        expected_version: i64,
        version: &DocumentVersion,
        satellite: Option<&Satellite>,
        idempotency: Option<&Idempotency>,
        actions: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError> {
        let company_id = document.company_id();
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        lock_version(&mut tx, version.id).await?;
        let invoice = document.doc_type() == DocType::NotaFiscal;
        let before = if invoice {
            competence::purchases_of_document(&mut tx, company_id, document.id()).await?
        } else {
            Vec::new()
        };
        let held = !before.is_empty() && competence::try_lock_shared(&mut tx, company_id).await?;
        if let Some(key) = satellite.and_then(Satellite::access_key) {
            lock_access_key(&mut tx, company_id, key.as_str()).await?;
        }
        let Some(current) = locked_document(&mut tx, company_id, document.id(), false).await?
        else {
            return Ok(Saved::DocumentGone);
        };
        if current.is_purged() {
            return Ok(Saved::DocumentGone);
        }
        let purchases = if invoice {
            competence::purchases_of_document(&mut tx, company_id, document.id()).await?
        } else {
            Vec::new()
        };
        let (covered, late): (Vec<Uuid>, Vec<Uuid>) = if held {
            (purchases, Vec::new())
        } else {
            (Vec::new(), purchases)
        };
        let step = Step::lock(
            &mut tx,
            company_id,
            held,
            &covered,
            &incoming_of(satellite, Some(version)),
            &[],
        )
        .await?;
        if let Some(idempotency) = idempotency
            && let Some(stored) = claim_idempotency(&mut tx, idempotency).await?
        {
            return Ok(Saved::Replayed(stored));
        }
        if current.version() != expected_version
            || (current.is_refund() && proves_a_refund(&mut tx, company_id, current.id()).await?)
        {
            return Ok(Saved::VersionChanged);
        }
        sqlx::query(
            "UPDATE finance.document_versions SET superseded_by = $3, superseded_at = now()
             WHERE company_id = $1 AND document_id = $2 AND superseded_at IS NULL",
        )
        .bind(company_id)
        .bind(document.id())
        .bind(version.id)
        .execute(&mut *tx)
        .await?;
        insert_version(&mut tx, version).await?;
        sqlx::query(
            "UPDATE finance.documents SET version = $3, updated_at = $4
             WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(document.id())
        .bind(document.version())
        .bind(document.updated_at())
        .execute(&mut *tx)
        .await?;
        match write_satellite(&mut tx, document, satellite).await {
            Ok(()) => {}
            Err(error) if key_taken(&error) => return Ok(Saved::KeyTaken),
            Err(error) => return Err(error.into()),
        }
        step.finish(&mut tx, company_id, &audit_of(&actions, company_id), &late)
            .await?;
        for action in &actions {
            outbox::enqueue(&mut tx, action, &[]).await?;
        }
        tx.commit().await?;
        Ok(Saved::Created)
    }

    async fn versions(
        &self,
        company_id: Uuid,
        document_id: Uuid,
    ) -> Result<Vec<DocumentVersion>, RepositoryError> {
        sqlx::query_as::<_, VersionRow>(concat!(
            "SELECT ",
            version_columns!(),
            " FROM finance.document_versions WHERE company_id = $1 AND document_id = $2
              ORDER BY number"
        ))
        .bind(company_id)
        .bind(document_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(VersionRow::into_version)
        .collect()
    }

    async fn title_documents(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
        hidden_partners: &[Uuid],
        sees_restricted: bool,
    ) -> Result<HashMap<Uuid, TitleDocuments>, RepositoryError> {
        if title_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(Uuid, bool, bool, bool, bool, i64, i64, bool)> = sqlx::query_as(
            concat!("WITH ", restricted_documents!("$3"), ", ids AS (
               SELECT t.id AS title_id FROM finance.titles t
               WHERE t.company_id = $1 AND t.id = ANY($2)
             ), docs AS (
               SELECT i.title_id, l.document_id, true AS own
               FROM ids i
               JOIN finance.document_links l ON l.title_id = i.title_id AND l.unlinked_at IS NULL
               JOIN finance.documents d ON d.id = l.document_id AND d.purged_at IS NULL
               UNION ALL
               SELECT i.title_id, l.document_id, false
               FROM ids i
               JOIN finance.settlements s ON s.title_id = i.title_id AND s.company_id = $1
               JOIN finance.document_links l ON l.settlement_id = s.id AND l.unlinked_at IS NULL
               JOIN finance.documents d ON d.id = l.document_id AND d.purged_at IS NULL
             )
             SELECT i.title_id,
                    EXISTS (SELECT 1 FROM finance.payroll_titles p
                            WHERE p.company_id = $1 AND p.title_id = i.title_id),
                    EXISTS (SELECT 1 FROM finance.titles_missing_receipt m
                            WHERE m.company_id = $1 AND m.title_id = i.title_id),
                    EXISTS (SELECT 1 FROM finance.titles_missing_invoice m
                            WHERE m.company_id = $1 AND m.title_id = i.title_id),
                    EXISTS (SELECT 1 FROM finance.titles_receipt_mismatch m
                            WHERE m.company_id = $1 AND m.title_id = i.title_id),
                    (SELECT count(DISTINCT x.document_id) FROM docs x WHERE x.title_id = i.title_id),
                    (SELECT count(DISTINCT x.document_id) FROM docs x
                     WHERE x.title_id = i.title_id AND x.own),
                    NOT $4 AND (
                      EXISTS (SELECT 1 FROM docs x
                              JOIN restricted_documents r ON r.document_id = x.document_id
                              WHERE x.title_id = i.title_id)
                      OR EXISTS (SELECT 1 FROM restricted_titles r WHERE r.title_id = i.title_id))
             FROM ids i"),
        )
        .bind(company_id)
        .bind(title_ids)
        .bind(hidden_partners)
        .bind(sees_restricted)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    payroll,
                    missing_receipt,
                    missing_invoice,
                    receipt_mismatch,
                    documents,
                    own,
                    restricted,
                )| {
                    (
                        id,
                        TitleDocuments {
                            payroll,
                            missing_receipt,
                            missing_invoice,
                            receipt_mismatch,
                            documents,
                            own_documents: own,
                            restricted,
                        },
                    )
                },
            )
            .collect())
    }

    async fn settlement_documents(
        &self,
        company_id: Uuid,
        settlement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, SettlementDocuments>, RepositoryError> {
        if settlement_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<(Uuid, i64, bool)> = sqlx::query_as(
            "SELECT s.id,
                    (SELECT count(DISTINCT l.document_id) FROM finance.document_links l
                     JOIN finance.documents d ON d.id = l.document_id AND d.purged_at IS NULL
                     WHERE l.settlement_id = s.id AND l.unlinked_at IS NULL),
                    (s.deleted_at IS NULL AND s.kind IN ('payment', 'intercompany') AND NOT EXISTS (
                       SELECT 1 FROM finance.document_links l
                       JOIN finance.documents d ON d.id = l.document_id AND d.purged_at IS NULL
                       WHERE l.settlement_id = s.id AND l.unlinked_at IS NULL
                         AND l.doc_type IN ('comprovante', 'recibo') AND NOT d.refund))
             FROM finance.settlements s WHERE s.company_id = $1 AND s.id = ANY($2)",
        )
        .bind(company_id)
        .bind(settlement_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, documents, receipt_missing)| {
                (
                    id,
                    SettlementDocuments {
                        documents,
                        receipt_missing,
                    },
                )
            })
            .collect())
    }

    async fn links_of_title_tree(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<DocumentLink>, RepositoryError> {
        sqlx::query_as::<_, LinkRow>(
            "SELECT id, company_id, document_id, doc_type, target, title_id, settlement_id,
                    card_bill_payment_id, linked_by, linked_at, unlinked_by, unlinked_at
             FROM finance.document_links
             WHERE company_id = $1 AND (title_id = $2 OR settlement_id IN (
               SELECT id FROM finance.settlements WHERE company_id = $1 AND title_id = $2))
             ORDER BY linked_at, id",
        )
        .bind(company_id)
        .bind(title_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(LinkRow::into_link)
        .collect()
    }

    async fn purge_candidates(
        &self,
        today: NaiveDate,
        cutoff: NaiveDate,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<(Uuid, Uuid)>, RepositoryError> {
        let sql = format!(
            "SELECT d.company_id, d.id FROM finance.documents d
             JOIN finance.document_retention r ON r.document_id = d.id
             WHERE d.purged_at IS NULL AND ($3::uuid IS NULL OR d.id > $3)
               AND {NO_VISIBLE_LINK} AND {}
             ORDER BY d.id LIMIT $4",
            RETENTION_ENDED
                .replace("$CUTOFF", "$2")
                .replace("$TODAY", "$1")
        );
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(today)
            .bind(cutoff)
            .bind(after)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }

    async fn purge(
        &self,
        company_id: Uuid,
        document_id: Uuid,
        today: NaiveDate,
        cutoff: NaiveDate,
        purge_action: &PurgeAction<'_>,
    ) -> Result<Option<Vec<DocumentVersion>>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let Some(document) = locked_document(&mut tx, company_id, document_id, true).await? else {
            return Ok(None);
        };
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM finance.documents d
             JOIN finance.document_retention r ON r.document_id = d.id
             WHERE d.company_id = $3 AND d.id = $4 AND {NO_VISIBLE_LINK} AND {})",
            RETENTION_ENDED
                .replace("$CUTOFF", "$2")
                .replace("$TODAY", "$1")
        );
        let due: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(today)
            .bind(cutoff)
            .bind(company_id)
            .bind(document_id)
            .fetch_one(&mut *tx)
            .await?;
        if !due {
            return Ok(None);
        }
        let restricted = is_restricted(&mut tx, company_id, document_id).await?;
        let versions = mark_purged(&mut tx, &document).await?;
        outbox::enqueue(
            &mut tx,
            &purge_action(&document, &versions, restricted),
            &[],
        )
        .await?;
        tx.commit().await?;
        Ok(Some(versions))
    }

    async fn objects_pending(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<DocumentVersion>, RepositoryError> {
        sqlx::query_as::<_, VersionRow>(concat!(
            "SELECT ",
            version_columns!(),
            " FROM finance.document_versions
              WHERE purged_at IS NOT NULL AND objects_deleted_at IS NULL
                AND ($1::uuid IS NULL OR id > $1)
              ORDER BY id LIMIT $2"
        ))
        .bind(after)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(VersionRow::into_version)
        .collect()
    }

    async fn objects_deleted(&self, version_ids: &[Uuid]) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE finance.document_versions SET objects_deleted_at = now()
             WHERE id = ANY($1) AND purged_at IS NOT NULL AND objects_deleted_at IS NULL",
        )
        .bind(version_ids)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn sweep_idempotency(&self, before: DateTime<Utc>) -> Result<u64, RepositoryError> {
        Ok(
            sqlx::query("DELETE FROM finance.document_idempotency WHERE created_at < $1")
                .bind(before)
                .execute(&self.pool)
                .await?
                .rows_affected(),
        )
    }

    async fn project_fiscal_note(&self, note: &FiscalNote) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        let held = competence::try_lock_shared(&mut tx, note.company_id).await?;
        if let Some(key) = &note.access_key {
            lock_access_key(&mut tx, note.company_id, key).await?;
        }
        let before = sqlx::query_as::<_, ProjectionRow>(
            "SELECT direction, status, operation, operation_id, title_id, issued_on
             FROM finance.fiscal_notes WHERE invoice_id = $1 AND company_id = $2 FOR UPDATE",
        )
        .bind(note.invoice_id)
        .bind(note.company_id)
        .fetch_optional(&mut *tx)
        .await?;
        let changed: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO finance.fiscal_notes
               (invoice_id, company_id, access_key, direction, status, operation, operation_id,
                title_id, source_version, updated_at, issued_on)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, now(), $10)
             ON CONFLICT (invoice_id) DO UPDATE SET
               access_key = EXCLUDED.access_key, direction = EXCLUDED.direction,
               status = EXCLUDED.status, operation = EXCLUDED.operation,
               operation_id = EXCLUDED.operation_id, title_id = EXCLUDED.title_id,
               source_version = EXCLUDED.source_version, updated_at = EXCLUDED.updated_at,
               issued_on = COALESCE(EXCLUDED.issued_on, finance.fiscal_notes.issued_on)
             WHERE finance.fiscal_notes.source_version < EXCLUDED.source_version
               AND finance.fiscal_notes.company_id = EXCLUDED.company_id
             RETURNING invoice_id",
        )
        .bind(note.invoice_id)
        .bind(note.company_id)
        .bind(&note.access_key)
        .bind(&note.direction)
        .bind(if note.active { "active" } else { "inactive" })
        .bind(&note.operation)
        .bind(note.operation_id)
        .bind(note.title_id)
        .bind(note.version)
        .bind(note.issued_on)
        .fetch_optional(&mut *tx)
        .await?;
        let canceled = changed.is_some()
            && !note.purged
            && !note.replay
            && !note.homologation
            && !note.active
            && before
                .as_ref()
                .is_some_and(|row| row.direction == "issued" && row.status == "active");
        if canceled {
            sqlx::query(
                "INSERT INTO finance.month_close_marks
                   (id, company_id, month_close_id, month, kind, invoice_id, invoice_number,
                    occurred_at)
                 SELECT $1, c.company_id, c.id, c.month, 'sefaz_cancellation', n.invoice_id, $4,
                        now()
                 FROM finance.fiscal_notes n
                 JOIN finance.month_closes c
                   ON c.company_id = n.company_id AND c.reopened_at IS NULL
                  AND c.month = date_trunc('month', n.issued_on)::date
                 WHERE n.invoice_id = $2 AND n.company_id = $3
                 ON CONFLICT (month_close_id, invoice_id) DO NOTHING",
            )
            .bind(Uuid::now_v7())
            .bind(note.invoice_id)
            .bind(note.company_id)
            .bind(note.number)
            .execute(&mut *tx)
            .await?;
        }
        if changed.is_some() && note.purged {
            // DBA L-3: a purge is a tombstone (inactive, no key) by version, never a DELETE, so
            // a late older event cannot bring the note back.
            sqlx::query(
                "UPDATE finance.document_invoices SET fiscal_invoice_id = NULL
                 WHERE company_id = $1 AND fiscal_invoice_id = $2",
            )
            .bind(note.company_id)
            .bind(note.invoice_id)
            .execute(&mut *tx)
            .await?;
        }
        if changed.is_some()
            && note.active
            && let Some(key) = &note.access_key
        {
            sqlx::query(
                "UPDATE finance.document_invoices SET fiscal_invoice_id = $3
                 WHERE company_id = $1 AND access_key = $2 AND fiscal_invoice_id IS NULL",
            )
            .bind(note.company_id)
            .bind(key)
            .bind(note.invoice_id)
            .execute(&mut *tx)
            .await?;
        }
        if changed.is_some() {
            let after = ProjectionRow {
                direction: note.direction.clone(),
                status: if note.active { "active" } else { "inactive" }.to_string(),
                operation: note.operation.clone(),
                operation_id: note.operation_id,
                title_id: note.title_id,
                issued_on: note
                    .issued_on
                    .or(before.as_ref().and_then(|row| row.issued_on)),
            };
            if before.as_ref() != Some(&after) {
                let mut titles = Vec::new();
                let mut purchases = Vec::new();
                for row in before.iter().chain(std::iter::once(&after)) {
                    if row.direction != "received" {
                        continue;
                    }
                    if row.operation.as_deref() == Some("purchase") {
                        purchases.extend(row.operation_id);
                    }
                    titles.extend(row.title_id);
                }
                purchases.extend(
                    competence::purchases_behind_titles(&mut tx, note.company_id, &titles).await?,
                );
                purchases.sort();
                purchases.dedup();
                if !purchases.is_empty() {
                    let audit = CompetenceAudit {
                        caller: Caller::system(note.request_id),
                        company_id: note.company_id,
                        assistant_connection_id: None,
                        trigger: CompetenceTrigger::FiscalNote,
                        run_id: None,
                        forced: false,
                        replay: note.replay,
                        requested_by: None,
                    };
                    if held {
                        let mode = if note.replay {
                            PlanMode::Replay
                        } else {
                            PlanMode::Live
                        };
                        competence::Live::lock(
                            &mut tx,
                            note.company_id,
                            &purchases,
                            &competence::Incoming::default(),
                            &[],
                        )
                        .await?
                        .finish(&mut tx, &audit, mode, None, &[], today())
                        .await?;
                    } else {
                        competence::enqueue_stale(
                            &mut tx,
                            &audit.caller,
                            note.company_id,
                            &purchases,
                            "fiscal_note",
                            note.replay,
                        )
                        .await?;
                    }
                }
            }
        }
        tx.commit().await?;
        Ok(changed.is_some())
    }

    async fn fiscal_note_by_key(
        &self,
        company_id: Uuid,
        access_key: &str,
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT invoice_id FROM finance.fiscal_notes
             WHERE company_id = $1 AND access_key = $2 AND status = 'active'
             ORDER BY updated_at DESC, invoice_id LIMIT 1",
        )
        .bind(company_id)
        .bind(access_key)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn title_fiscal_notes(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<(Uuid, Option<String>)>, RepositoryError> {
        Ok(sqlx::query_as(
            "SELECT fn.invoice_id, fn.access_key FROM finance.titles t
             JOIN finance.fiscal_notes fn ON fn.company_id = t.company_id AND fn.status = 'active'
              AND (fn.title_id = t.id
                OR (t.reversed_by_offset_id IS NULL
                    AND fn.operation = t.origin AND fn.operation_id = t.origin_id)
                OR (t.reversed_by_offset_id IS NULL
                    AND t.origin = 'sale_allocation' AND fn.operation = 'sale'
                    AND fn.operation_id = (SELECT a.sale_id FROM finance.sale_allocations a
                                           WHERE a.id = t.origin_id AND a.company_id = t.company_id)))
             WHERE t.company_id = $1 AND t.id = $2
             ORDER BY fn.updated_at, fn.invoice_id",
        )
        .bind(company_id)
        .bind(title_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn sale_notes(
        &self,
        company_id: Uuid,
        sale_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<(Uuid, Option<String>)>>, RepositoryError> {
        let mut notes: HashMap<Uuid, Vec<(Uuid, Option<String>)>> = HashMap::new();
        if sale_ids.is_empty() {
            return Ok(notes);
        }
        for (sale_id, invoice_id, access_key) in sqlx::query_as::<_, (Uuid, Uuid, Option<String>)>(
            "SELECT operation_id, invoice_id, access_key FROM finance.fiscal_notes
             WHERE company_id = $1 AND status = 'active' AND operation = 'sale'
               AND operation_id = ANY($2)
             ORDER BY updated_at, invoice_id",
        )
        .bind(company_id)
        .bind(sale_ids)
        .fetch_all(&self.pool)
        .await?
        {
            notes
                .entry(sale_id)
                .or_default()
                .push((invoice_id, access_key));
        }
        Ok(notes)
    }
}

fn brief(
    (id, title_id, offset_id, reversed, net, settled_on): (
        Uuid,
        Uuid,
        Option<Uuid>,
        bool,
        i64,
        NaiveDate,
    ),
) -> SettlementBrief {
    SettlementBrief {
        id,
        title_id,
        offset_id,
        reversed,
        net,
        settled_on,
    }
}

pub(super) async fn restricted_in(
    conn: &mut PgConnection,
    company_id: Uuid,
    document_ids: &[Uuid],
    hidden_partners: &[Uuid],
) -> Result<HashSet<Uuid>, RepositoryError> {
    if document_ids.is_empty() {
        return Ok(HashSet::new());
    }
    Ok(sqlx::query_scalar::<_, Uuid>(concat!(
        "WITH ",
        restricted_documents!("$3"),
        "
         SELECT document_id FROM restricted_documents WHERE document_id = ANY($2)"
    ))
    .bind(company_id)
    .bind(document_ids)
    .bind(hidden_partners)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect())
}

/// The documents linked to the titles `$1`, to their settlements, or to the payments of a credit
/// card's bill that has a purchase of one of them or its refund, also when another company's card
/// paid it.
macro_rules! documents_of_titles {
    () => {
        "SELECT l.document_id FROM finance.document_links l WHERE l.title_id = ANY($1)
         UNION
         SELECT l.document_id FROM finance.settlements s
         JOIN finance.document_links l ON l.settlement_id = s.id
         WHERE s.title_id = ANY($1)
         UNION
         SELECT l.document_id FROM (
           SELECT 'settlement' AS origin, s.id FROM finance.settlements s
           WHERE s.title_id = ANY($1)
           UNION ALL
           SELECT 'card_refund', r.id FROM finance.settlements s
           JOIN finance.expense_refunds r
             ON r.origin = 'settlement' AND r.origin_id = s.id AND r.company_id = s.company_id
           WHERE s.title_id = ANY($1)
           UNION ALL
           SELECT 'intercompany', pay.id FROM finance.settlements s
           JOIN finance.intercompany_payments pay
             ON pay.settlement_id = s.id AND pay.expense_company_id = s.company_id
           WHERE s.title_id = ANY($1)
         ) bought
         JOIN finance.transactions x ON x.origin = bought.origin AND x.origin_id = bought.id
         JOIN finance.card_entries e ON e.transaction_id = x.id
         JOIN finance.card_installments i ON i.entry_id = e.id
         JOIN finance.card_bill_payments y ON y.bill_id = i.bill_id
         JOIN finance.document_links l ON l.card_bill_payment_id = y.id"
    };
}

/// Marks the documents of a payroll title, those of the titles of its payments with another
/// company's account and of their refunds, and those of the payments of the bills it was bought on,
/// before the title takes a category that is not payroll.
pub async fn keep_documents_restricted(
    conn: &mut PgConnection,
    company_id: Uuid,
    title_id: Uuid,
    category_id: Uuid,
) -> Result<(), RepositoryError> {
    let titles: Vec<Uuid> = sqlx::query_scalar(
        "WITH leaving AS (
           SELECT t.id FROM finance.titles t
           JOIN finance.categories c ON c.id = t.category_id
           WHERE t.id = $2 AND t.company_id = $1 AND c.is_payroll
             AND NOT EXISTS (
               SELECT 1 FROM finance.categories n
               WHERE n.id = $3 AND n.company_id = $1 AND n.is_payroll)
         ), payments AS (
           SELECT i.id, i.payable_title_id, i.receivable_title_id
           FROM leaving
           JOIN finance.settlements s ON s.title_id = leaving.id AND s.company_id = $1
           JOIN finance.intercompany_payments i
             ON i.settlement_id = s.id AND i.expense_company_id = $1
         ), refunds AS (
           SELECT r.expense_receivable_id, r.account_payable_id
           FROM payments
           JOIN finance.intercompany_refunds r ON r.payment_id = payments.id
         )
         SELECT id FROM leaving
         UNION
         SELECT payable_title_id FROM payments WHERE payable_title_id IS NOT NULL
         UNION
         SELECT receivable_title_id FROM payments WHERE receivable_title_id IS NOT NULL
         UNION
         SELECT expense_receivable_id FROM refunds WHERE expense_receivable_id IS NOT NULL
         UNION
         SELECT account_payable_id FROM refunds WHERE account_payable_id IS NOT NULL",
    )
    .bind(company_id)
    .bind(title_id)
    .bind(category_id)
    .fetch_all(&mut *conn)
    .await?;
    if titles.is_empty() {
        return Ok(());
    }
    // The lock order of `link`: the documents (ascending id), then the titles.
    for sql in [
        concat!(
            "SELECT d.id FROM finance.documents d WHERE d.id IN (",
            documents_of_titles!(),
            ") ORDER BY d.id FOR UPDATE"
        ),
        "SELECT id FROM finance.titles WHERE id = ANY($1) ORDER BY id FOR UPDATE",
        concat!(
            "UPDATE finance.documents d SET restricted_sticky = true
             WHERE NOT d.restricted_sticky AND d.id IN (",
            documents_of_titles!(),
            ")"
        ),
    ] {
        sqlx::query(sql).bind(&titles).execute(&mut *conn).await?;
    }
    Ok(())
}

/// Deletes the links of a title and of its settlements (reversed ones included) before the
/// hard title purge, whose settlement cascade would otherwise violate the NO ACTION foreign
/// keys (M2). The caller audits each link.
pub async fn delete_title_links(
    conn: &mut PgConnection,
    company_id: Uuid,
    title_id: Uuid,
    audited: &[Uuid],
) -> Result<(), RepositoryError> {
    // The lock order of `link`: the documents (ascending id), then the title (recheck L-C).
    sqlx::query(
        "SELECT d.id FROM finance.documents d
         WHERE d.company_id = $1 AND d.id IN (
           SELECT l.document_id FROM finance.document_links l
           WHERE l.company_id = $1 AND (l.title_id = $2 OR l.settlement_id IN (
             SELECT id FROM finance.settlements WHERE company_id = $1 AND title_id = $2)))
         ORDER BY d.id FOR UPDATE",
    )
    .bind(company_id)
    .bind(title_id)
    .execute(&mut *conn)
    .await?;
    // DBA L-4: lock the title, then refuse when a link was added after the use case audited the
    // ones it purges.
    sqlx::query("SELECT id FROM finance.titles WHERE company_id = $1 AND id = $2 FOR UPDATE")
        .bind(company_id)
        .bind(title_id)
        .execute(&mut *conn)
        .await?;
    let unaudited: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM finance.document_links l
         WHERE l.company_id = $1 AND NOT (l.id = ANY($3)) AND (l.title_id = $2 OR l.settlement_id IN (
           SELECT id FROM finance.settlements WHERE company_id = $1 AND title_id = $2)))",
    )
    .bind(company_id)
    .bind(title_id)
    .bind(audited)
    .fetch_one(&mut *conn)
    .await?;
    if unaudited {
        return Err(super::conflict("document_links"));
    }
    // DBA N-M1 / S-3: before the link rows go, keep what they carried: the sticky
    // restriction of a payroll title, and the detach time for the retention floor.
    sqlx::query(
        "UPDATE finance.documents d
         SET detached_at = now(),
             restricted_sticky = d.restricted_sticky OR EXISTS (
               SELECT 1 FROM finance.payroll_titles p WHERE p.company_id = $1 AND p.title_id = $2)
         WHERE d.company_id = $1 AND d.id IN (
           SELECT l.document_id FROM finance.document_links l
           WHERE l.company_id = $1 AND (l.title_id = $2 OR l.settlement_id IN (
             SELECT id FROM finance.settlements WHERE company_id = $1 AND title_id = $2)))",
    )
    .bind(company_id)
    .bind(title_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM finance.document_links
         WHERE company_id = $1 AND (title_id = $2 OR settlement_id IN (
           SELECT id FROM finance.settlements WHERE company_id = $1 AND title_id = $2))",
    )
    .bind(company_id)
    .bind(title_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}
