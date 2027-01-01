use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::nfe::Duplicata;
use shared_kernel::{DomainError, Page, PageRequest, RepositoryError, UseCaseError};

use super::import_repository::{KeyedNote, NoteOutcome, NoteWrite, TitleGuard};
use uuid::Uuid;

use crate::enterprise::entities::correction::InvoiceCorrection;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::entities::number_voiding::{NumberRange, NumberVoiding};
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceDirection, InvoiceKind, InvoiceOperation, IssueStatus, OperationKind,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::vehicle::VehicleUf;

pub const ACTIVE_SALE_CONFLICT: &str = "issued_invoices_active_sale_key";
pub const RULE_CHANGED_CONFLICT: &str = "fiscal.tax_rules.revision";

/// Refuses a change by who saw another link: `expected` is the operation the person saw, when the
/// request tells it, and `linked` the one the note has now.
pub fn check_expected_link(
    expected: Option<Option<Uuid>>,
    linked: Option<Uuid>,
) -> Result<(), UseCaseError> {
    if expected.is_none_or(|seen| seen == linked) {
        return Ok(());
    }
    let message = match linked {
        Some(_) => "Esta nota já foi ligada. Atualize para ver.",
        None => "A ligação desta nota foi desfeita. Atualize para ver.",
    };
    Err(UseCaseError::Conflict {
        code: "conflict",
        message: message.to_string(),
    })
}

pub fn ticket_has_invoice(number: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Rule {
        code: "ticket_has_invoice",
        message: format!("Este ticket já está ligado à nota {number}."),
    })
}

/// The scale ticket of a note, with the code it had when they were tied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteTicket {
    pub id: Uuid,
    pub code: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvoiceFilter {
    pub direction: Option<InvoiceDirection>,
    pub kind: Option<InvoiceKind>,
    pub status: Option<IssueStatus>,
    pub operation: Option<OperationKind>,
    pub operation_id: Option<Uuid>,
    pub document: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub ticket_id: Option<Uuid>,
    /// The removed notes too.
    pub with_removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewFile {
    pub kind: FileKind,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub kind: FileKind,
    pub content_type: String,
    pub size: i64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileContent {
    Inline(Vec<u8>),
    Stored { key: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFile {
    pub info: FileInfo,
    pub content: FileContent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedDetails {
    pub company_role: String,
    pub source: String,
    pub signature: String,
    pub signature_problem: Option<String>,
    pub signature_kept_by: Option<Uuid>,
    pub signature_kept_at: Option<DateTime<Utc>>,
    pub protocol_status: Option<i16>,
    pub protocol_number: Option<String>,
    pub duplicatas: String,
    pub duplicatas_count: i64,
    pub duplicatas_total: i64,
}

#[async_trait]
pub trait InvoiceRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Invoice>, RepositoryError>;

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Invoice>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &InvoiceFilter,
        page: &PageRequest,
    ) -> Result<Page<Invoice>, RepositoryError>;

    async fn issued_for(
        &self,
        company_id: Uuid,
        operation: InvoiceOperation,
    ) -> Result<Vec<Invoice>, RepositoryError>;

    async fn processing(
        &self,
        company_id: Uuid,
        processing_before: DateTime<Utc>,
    ) -> Result<Vec<Invoice>, RepositoryError>;

    async fn unanswered_cancellations(
        &self,
        company_id: Uuid,
        sent_before: DateTime<Utc>,
    ) -> Result<Vec<Invoice>, RepositoryError>;

    async fn corrections(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Vec<InvoiceCorrection>, RepositoryError>;

    async fn sending_corrections(
        &self,
        company_id: Uuid,
        sent_before: DateTime<Utc>,
    ) -> Result<Vec<InvoiceCorrection>, RepositoryError>;

    async fn correction_xml(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        sequence: i16,
    ) -> Result<Option<Vec<u8>>, RepositoryError>;

    async fn register_correction(
        &self,
        correction: &InvoiceCorrection,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save_correction(
        &self,
        correction: &InvoiceCorrection,
        event_xml: Option<&str>,
        action: Option<&ActionPerformed>,
    ) -> Result<(), RepositoryError>;

    async fn rejected_in_range(
        &self,
        company_id: Uuid,
        range: &NumberRange,
    ) -> Result<Vec<Invoice>, RepositoryError>;

    async fn number_in_use(
        &self,
        company_id: Uuid,
        range: &NumberRange,
    ) -> Result<Option<(i64, IssueStatus)>, RepositoryError>;

    async fn overlapping_voiding(
        &self,
        company_id: Uuid,
        range: &NumberRange,
    ) -> Result<Option<NumberVoiding>, RepositoryError>;

    async fn voidings(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<NumberVoiding>, RepositoryError>;

    async fn find_voiding(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<NumberVoiding>, RepositoryError>;

    async fn sending_voidings(
        &self,
        company_id: Uuid,
        sent_before: DateTime<Utc>,
    ) -> Result<Vec<NumberVoiding>, RepositoryError>;

    async fn voiding_xml(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Vec<u8>>, RepositoryError>;

    /// Refused with `Conflict` when the profile's state is no longer `state`, the one the
    /// request is sent with.
    async fn register_voiding(
        &self,
        voiding: &NumberVoiding,
        state: &str,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save_voiding(
        &self,
        voiding: &NumberVoiding,
        xml: Option<&str>,
        action: Option<&ActionPerformed>,
        voided: &[(Invoice, ActionPerformed)],
    ) -> Result<(), RepositoryError>;

    async fn last_vehicle_ufs(
        &self,
        company_id: Uuid,
        plate_keys: &[String],
    ) -> Result<HashMap<String, VehicleUf>, RepositoryError>;

    async fn has_issued(
        &self,
        company_id: Uuid,
        environment: NfeEnvironment,
        series: i32,
    ) -> Result<bool, RepositoryError>;

    async fn highest_issued_number(
        &self,
        company_id: Uuid,
        environment: NfeEnvironment,
        series: i32,
    ) -> Result<Option<i64>, RepositoryError>;

    /// The first number from `number` on that no voiding, sending or registered, holds.
    async fn next_free_number(
        &self,
        company_id: Uuid,
        environment: NfeEnvironment,
        series: i32,
        number: i64,
    ) -> Result<i64, RepositoryError>;

    async fn details(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ReceivedDetails>, RepositoryError>;

    /// The duplicatas kept with a received note, in the order it printed them.
    async fn duplicatas(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Vec<Duplicata>, RepositoryError>;

    async fn linked_operations(
        &self,
        company_id: Uuid,
        operations: &[(OperationKind, Uuid)],
    ) -> Result<Vec<(OperationKind, Uuid)>, RepositoryError>;

    /// The notes of `ids` that are kept and linked to nothing.
    async fn unlinked(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<Uuid>, RepositoryError>;

    async fn files(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<FileInfo>>, RepositoryError>;

    async fn file(
        &self,
        company_id: Uuid,
        id: Uuid,
        kind: FileKind,
    ) -> Result<Option<StoredFile>, RepositoryError>;

    async fn late_remarks(
        &self,
        _company_id: Uuid,
        _ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, RepositoryError> {
        Ok(HashMap::new())
    }

    /// Refuses a received note whose month is closed: the month it was recorded in, or its own.
    async fn check_month(&self, company_id: Uuid, invoice_id: Uuid) -> Result<(), RepositoryError>;

    async fn saved_by(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError>;

    async fn register_received(
        &self,
        invoice: &Invoice,
        files: &[NewFile],
        action: &ActionPerformed,
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError>;

    async fn register_issued(
        &self,
        invoice: &Invoice,
        number: i64,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        invoice: &Invoice,
        previous: Option<IssueStatus>,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// Saves a `processing` note not sent yet: `invoice` is `read` signed, or rejected unsent. It is
    /// a conflict once the note left `processing`, was signed, or was sent anew since `read`.
    async fn save_unsent(
        &self,
        read: &Invoice,
        invoice: &Invoice,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save_with_mark(
        &self,
        invoice: &Invoice,
        previous: Option<IssueStatus>,
        marked_at: Option<DateTime<Utc>>,
        files: &[NewFile],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// Saves what a person changed in a received note: its data when `typed`, and its link when it
    /// comes with the `guard`, asked under the locks of the note and of its ticket. `expected` is the
    /// operation the person saw (`check_expected_link`).
    async fn save_received(
        &self,
        invoice: &Invoice,
        typed: bool,
        guard: Option<&dyn TitleGuard>,
        expected: Option<Option<Uuid>>,
        action: &ActionPerformed,
    ) -> Result<(), UseCaseError>;

    /// Saves the link of a received note to the purchase opened from it, whatever its month; false
    /// when `entry` was already handled. A conflict when the note is gone or its operation is no
    /// longer `previous`.
    async fn link_purchase(
        &self,
        invoice: &Invoice,
        previous: Option<Uuid>,
        entry: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, UseCaseError>;

    async fn ticket(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<NoteTicket>, RepositoryError>;

    /// Ties a received note to `ticket`, or unties it; a conflict when its ticket is no longer
    /// `previous`, and refused when another note has `ticket` (`ticket_has_invoice`). `guard` is
    /// asked about a tie under the locks of the note and of the ticket.
    async fn save_ticket(
        &self,
        invoice: &Invoice,
        previous: Option<Uuid>,
        ticket: Option<&NoteTicket>,
        guard: Option<&dyn TitleGuard>,
        action: &ActionPerformed,
    ) -> Result<(), UseCaseError>;

    async fn purge(
        &self,
        invoice: &Invoice,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn notes_by_keys(
        &self,
        company_id: Uuid,
        keys: &[shared_kernel::nfe::AccessKey],
    ) -> Result<Vec<KeyedNote>, RepositoryError>;

    async fn restore_received(
        &self,
        company_id: Uuid,
        write: &NoteWrite,
        guard: &dyn TitleGuard,
        actions: &[ActionPerformed],
        claim: Option<(&Attempt, Uuid)>,
    ) -> Result<NoteOutcome, UseCaseError>;
}
