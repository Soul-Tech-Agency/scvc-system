use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::{AccessKey, Duplicata};
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::invoice_repository::NoteTicket;
use crate::enterprise::entities::invoice::{Invoice, ReceivedData};
use crate::enterprise::entities::invoice_import::{Decision, ImportBatch, ImportRow};
use crate::enterprise::value_objects::import::{Creator, ImportStatus};
use crate::enterprise::value_objects::invoice::{FileKind, InvoiceDirection, InvoiceOperation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateOutcome {
    Created,
    MemberLimit,
    CompanyLimit,
}

#[derive(Debug, Default)]
pub struct BatchChanges {
    pub batch: Option<ImportBatch>,
    pub inserts: Vec<ImportRow>,
    pub updates: Vec<ImportRow>,
    pub tombstones: Vec<String>,
    pub actions: Vec<ActionPerformed>,
    pub found: Option<ImportRow>,
    pub idempotency: Option<IdempotencyEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotencyEntry {
    pub import_id: Uuid,
    pub caller: Creator,
    pub key: Uuid,
    pub request_hash: String,
    pub file_id: Uuid,
}

pub const IDEMPOTENCY_REUSED: &str =
    "Esta Idempotency-Key já foi usada com outro arquivo ou em outro lote.";

pub fn idempotency_reused() -> UseCaseError {
    UseCaseError::Conflict {
        code: "idempotency_key_reused",
        message: IDEMPOTENCY_REUSED.to_string(),
    }
}

pub type BatchChange =
    Box<dyn FnOnce(&ImportBatch, &mut Vec<ImportRow>) -> Result<BatchChanges, UseCaseError> + Send>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimOutcome {
    Claimed(ImportBatch),
    InProgress,
    Confirmed,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyedNote {
    pub invoice_id: Uuid,
    pub access_key: AccessKey,
    pub direction: InvoiceDirection,
    pub deleted_at: Option<DateTime<Utc>>,
    pub xml_sha256: Option<String>,
    pub has_superseded: bool,
    pub has_pdf: bool,
    pub signature: Option<String>,
    pub signed_digest: Option<String>,
    pub source: Option<String>,
    /// The purchase the note is linked to, which it keeps while it is removed.
    pub purchase_id: Option<Uuid>,
}

impl KeyedNote {
    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilePlace {
    Bucket(String),
    Inline(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteFile {
    pub kind: FileKind,
    pub place: FilePlace,
    pub size: i64,
    pub sha256: String,
    pub original_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteDetails {
    pub company_role: &'static str,
    pub source: &'static str,
    pub signature: &'static str,
    pub signature_problem: Option<&'static str>,
    pub signature_kept_by: Option<Uuid>,
    pub signature_kept_at: Option<DateTime<Utc>>,
    pub protocol_status: Option<i16>,
    pub protocol_number: Option<String>,
    pub import_id: Option<Uuid>,
    pub duplicatas: &'static str,
    pub signed_digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlChange {
    pub data: ReceivedData,
    pub details: NoteDetails,
    pub duplicatas: Vec<Duplicata>,
    pub file: NoteFile,
    pub supersede: bool,
    pub expected_xml_sha256: Option<String>,
    pub keep_duplicatas: bool,
}

/// Asked under the note's lock, which whoever makes a bill or a purchase from the note also takes.
#[async_trait]
pub trait TitleGuard: Send + Sync {
    /// Refuses `operation`, or no link, when the note's purchase or bill doesn't allow it.
    /// `tied` is the note's scale ticket.
    async fn check_link(
        &self,
        invoice_id: Uuid,
        operation: Option<InvoiceOperation>,
        tied: Option<&NoteTicket>,
    ) -> Result<(), UseCaseError>;

    /// Refuses a scale ticket that puts its load in the stock when the note's purchase already puts
    /// its goods there. Asked under the ticket's lock too, as `check_link` of a tied note.
    /// `input_purchase` is the purchase of supplies the note is linked to.
    async fn check_tie(
        &self,
        invoice_id: Uuid,
        ticket_id: Uuid,
        input_purchase: Option<Uuid>,
    ) -> Result<(), UseCaseError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteWrite {
    Create {
        invoice: Box<Invoice>,
        details: NoteDetails,
        duplicatas: Vec<Duplicata>,
        files: Vec<NoteFile>,
    },
    Change {
        invoice_id: Uuid,
        restore: bool,
        xml: Option<Box<XmlChange>>,
        details: Option<NoteDetails>,
        pdf: Option<NoteFile>,
        link: Option<InvoiceOperation>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteOutcome {
    Written {
        invoice_id: Uuid,
        pdf_added: bool,
    },
    KeyTaken,
    Gone,
    Stale,
    /// The note to change is of a closed month.
    MonthClosed,
}

pub struct ItemCommit<'a> {
    pub guard: Option<&'a dyn TitleGuard>,
    pub company_id: Uuid,
    pub import_id: Uuid,
    pub row: ImportRow,
    pub write: Option<NoteWrite>,
    pub action: Option<ActionPerformed>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemOutcome {
    Committed(NoteOutcome),
    Skipped,
    NotConfirming,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDeletion {
    pub storage_key: String,
    pub company_id: Uuid,
}

#[async_trait]
pub trait ImportRepository: Send + Sync {
    async fn create(
        &self,
        batch: &ImportBatch,
        action: &ActionPerformed,
    ) -> Result<CreateOutcome, RepositoryError>;

    async fn find(
        &self,
        company_id: Uuid,
        created_by: &Creator,
        id: Uuid,
    ) -> Result<Option<ImportBatch>, RepositoryError>;

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ImportBatch>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        created_by: &Creator,
        status: Option<ImportStatus>,
        page: &PageRequest,
    ) -> Result<Page<ImportBatch>, RepositoryError>;

    async fn rows(
        &self,
        company_id: Uuid,
        import_id: Uuid,
    ) -> Result<Vec<ImportRow>, RepositoryError>;

    async fn change(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        apply: BatchChange,
    ) -> Result<BatchChanges, UseCaseError>;

    /// Which of these stored objects have neither a row nor a pending deletion. Waits, for a
    /// limited time, for a change of the batch still being saved; an error means unknown.
    async fn unrecorded_objects(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, RepositoryError>;

    async fn notes_by_keys(
        &self,
        company_id: Uuid,
        keys: &[AccessKey],
    ) -> Result<Vec<KeyedNote>, RepositoryError>;

    async fn claim_confirm(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        decisions: &[(Uuid, Decision)],
        resume: bool,
    ) -> Result<ClaimOutcome, RepositoryError>;

    async fn commit_item(&self, item: ItemCommit<'_>) -> Result<ItemOutcome, UseCaseError>;

    async fn finish_confirm(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        confirmed_by: Creator,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// Zips waiting to expand, fewest failed attempts first, so a zip that keeps
    /// failing goes behind the others (of any company). One that failed is left out until
    /// its next try is due (`EXPAND_AGAIN_AFTER`).
    async fn expanding(&self, limit: i64) -> Result<Vec<ImportRow>, RepositoryError>;

    /// Counts a failed expansion of a zip still `expanding`; answers the attempts so far
    /// (0 when the row is no longer expanding).
    async fn expand_failed(&self, company_id: Uuid, file_id: Uuid) -> Result<i16, RepositoryError>;

    /// The caller's use of an `Idempotency-Key` in this batch (K-I L1: keys are per
    /// batch; the same key in another batch is a new request).
    async fn idempotency(
        &self,
        company_id: Uuid,
        import_id: Uuid,
        caller: &Creator,
        key: Uuid,
    ) -> Result<Vec<IdempotencyEntry>, RepositoryError>;

    /// Open or confirming key batches of every company, by id, after `after`
    /// (keyset page), so the revocation check reaches all of them.
    async fn key_batches(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<ImportBatch>, RepositoryError>;

    async fn due_for_expiry(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<ImportBatch>, RepositoryError>;

    async fn stalled_confirms(
        &self,
        started_before: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<ImportBatch>, RepositoryError>;

    async fn delete_old(&self, before: DateTime<Utc>, limit: i64) -> Result<u64, RepositoryError>;

    async fn pending_deletions(&self, limit: i64) -> Result<Vec<PendingDeletion>, RepositoryError>;

    async fn forget_deletion(&self, deletion: &PendingDeletion) -> Result<(), RepositoryError>;
}
