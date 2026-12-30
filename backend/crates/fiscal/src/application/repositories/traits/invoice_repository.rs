use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError, UseCaseError};

use super::import_repository::{KeyedNote, NoteOutcome, NoteWrite, TitleGuard};
use uuid::Uuid;

use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceDirection, InvoiceKind, InvoiceOperation, IssueStatus, OperationKind,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::vehicle::VehicleUf;

pub const ACTIVE_SALE_CONFLICT: &str = "issued_invoices_active_sale_key";
pub const RULE_CHANGED_CONFLICT: &str = "fiscal.tax_rules.revision";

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

    async fn details(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ReceivedDetails>, RepositoryError>;

    async fn linked_operations(
        &self,
        company_id: Uuid,
        operations: &[(OperationKind, Uuid)],
    ) -> Result<Vec<(OperationKind, Uuid)>, RepositoryError>;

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

    async fn save_link(
        &self,
        invoice: &Invoice,
        action: &ActionPerformed,
        guard: &dyn TitleGuard,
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
