use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::ContentDigest;
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::document::{
    Document, DocumentLink, DocumentVersion, LIMIT_PER_TARGET, LinkTarget, Satellite,
    SignatureStatus,
};
use crate::enterprise::value_objects::doc_type::DocType;

/// What the use cases need of a target before reading a body (Decision 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetInfo {
    pub target: LinkTarget,
    /// The title: the target itself or the settlement's; `None` for a bill's payment.
    pub title_id: Option<Uuid>,
    /// `None` for a payable without a payee (build/be-payables-payee, DBA N-M2).
    pub partner_id: Option<Uuid>,
    /// `Title::is_payroll()` through the `finance.payroll_titles` view; for a bill's payment, any
    /// purchase of the bill is one (ADR 0053 D5).
    pub payroll: bool,
    pub settlement_reversed: bool,
    pub settlement_offset: bool,
    /// Visible links on this target (H1), against the limit of 10.
    pub visible_links: i64,
    /// One of them is the proof of a refund, which has a place of its own beyond the limit.
    pub has_refund: bool,
    /// The money of this payment stayed as the customer's credit: once reversed, it still takes the
    /// proof that it was given back.
    pub credited: bool,
}

impl TargetInfo {
    pub fn is_full(&self, refund: bool) -> bool {
        let counted = self.visible_links - i64::from(self.has_refund);
        counted >= LIMIT_PER_TARGET && !(refund && !self.has_refund)
    }
}

/// The words of an attach target (ADR 0023 Decision 3): its title and, for a settlement, its own
/// figures. Reversed settlements are included; removed titles are not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetLabel {
    pub target: LinkTarget,
    pub title_kind: String,
    pub title_description: String,
    pub settlement: Option<SettlementLabel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementLabel {
    pub installment_number: i16,
    /// `amount + interest - discount`.
    pub net: i64,
    pub settled_on: NaiveDate,
}

/// A link as listed, with what is derived from its target (Decision 4, "Reversal labeling").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkView {
    pub link: DocumentLink,
    /// The title: the target itself or the settlement's; `None` for a bill's payment.
    pub title_id: Option<Uuid>,
    pub settlement_reversed: bool,
    /// Of a proof of a refund: a reversal, or a live return of a credit, was made on it.
    pub proves_refund: bool,
    pub visible: bool,
    /// The title's kind (`payable`/`receivable`) and description, to name the target; a bill's
    /// payment is named by its transaction.
    pub title_kind: String,
    pub title_description: String,
}

/// One document with everything its answers show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentView {
    pub document: Document,
    pub current: DocumentVersion,
    pub satellite: Option<Satellite>,
    /// Every link row ever made, unlinked ones included.
    pub links: Vec<LinkView>,
    pub previous_versions: i64,
    /// Sticky restriction (M7).
    pub restricted: bool,
    /// For a comprovante/recibo with an amount: the effective total of its active payments.
    pub linked_net: Option<LinkedNet>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedNet {
    pub total: i64,
    pub settlements: Vec<(Uuid, i64)>,
}

impl DocumentView {
    pub fn visible_links(&self) -> impl Iterator<Item = &LinkView> {
        self.links.iter().filter(|link| link.visible)
    }

    pub fn is_visible(&self) -> bool {
        !self.document.is_purged() && self.links.iter().any(|link| link.visible)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
pub enum DuplicateReason {
    SameFile,
    SameAccessKey,
    SameTransaction,
}

impl DuplicateReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SameFile => "same_file",
            Self::SameAccessKey => "same_access_key",
            Self::SameTransaction => "same_transaction",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateMatch {
    pub document_id: Uuid,
    pub reason: DuplicateReason,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DuplicateQuery {
    pub sha256: Option<String>,
    pub access_key: Option<String>,
    pub transaction_id: Option<String>,
    pub except: Option<Uuid>,
}

/// The finance document holding a key (Decision 6; Amendment 4 `DocumentDirectory`).
#[derive(Debug, Clone)]
pub struct KeyHolder {
    pub document_id: Uuid,
    pub restricted: bool,
    pub signature: Option<SignatureStatus>,
    pub content_digest: Option<ContentDigest>,
    /// The current version's SHA-256: the same bytes are proof of possession (AC-60).
    pub sha256: String,
    /// The same, when its media is XML.
    pub xml_sha256: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentFilter {
    pub doc_type: Option<DocType>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub title_id: Option<Uuid>,
    pub settlement_id: Option<Uuid>,
    pub card_bill_payment_id: Option<Uuid>,
    /// Already normalized by the kernel rule.
    pub q: Option<String>,
    pub duplicate: Option<bool>,
}

/// What the caller may see (Decisions 8 and 9), applied wherever documents are listed or read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visibility {
    pub titles: bool,
    pub settlements: bool,
    pub payroll: bool,
}

/// A new document with its first version, satellite and links, in one transaction.
#[derive(Debug, Clone)]
pub struct NewDocument {
    pub document: Document,
    pub version: DocumentVersion,
    pub satellite: Option<Satellite>,
    pub links: Vec<DocumentLink>,
    /// The caller holds Folha: a restricted document may answer as the "same bytes" one.
    pub see_restricted: bool,
    pub hidden_partners: Vec<Uuid>,
}

/// Who owns an `Idempotency-Key`: a session's user or an integration key, whose ids may
/// coincide (ADR 0018 G-7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdempotencyCaller {
    User(Uuid),
    Integration(Uuid),
}

impl IdempotencyCaller {
    /// The `caller_kind` column value.
    pub fn kind(self) -> &'static str {
        match self {
            Self::User(_) => "user",
            Self::Integration(_) => "integration",
        }
    }

    pub fn id(self) -> Uuid {
        match self {
            Self::User(id) | Self::Integration(id) => id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Idempotency {
    pub company_id: Uuid,
    pub caller: IdempotencyCaller,
    pub key: Uuid,
    pub request_hash: String,
    pub document_id: Uuid,
    pub version_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredIdempotency {
    pub request_hash: String,
    pub document_id: Uuid,
    pub version_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    Created,
    /// The same `Idempotency-Key` was saved first by another request (L10).
    Replayed(StoredIdempotency),
    /// A document with the same current bytes is already visibly linked to every target.
    SameBytes(Uuid),
    /// Another document took the access key meanwhile (the unique index, L4).
    KeyTaken,
    TargetGone(LinkTarget),
    SettlementReversed(LinkTarget),
    LimitReached(LinkTarget),
    /// The document to link or replace was purged or does not exist (H2).
    DocumentGone,
    /// The optimistic `version` did not match.
    VersionChanged,
    /// A target is already visibly linked to this document.
    AlreadyLinked(LinkTarget),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unlinked {
    pub last_link: bool,
    pub purged_versions: Vec<DocumentVersion>,
}

/// The audit record of a purge, built from what the locked transaction purges; the flag says
/// whether the document is Folha-restricted.
pub type PurgeAction<'a> =
    dyn Fn(&Document, &[DocumentVersion], bool) -> ActionPerformed + Send + Sync + 'a;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TitleDocuments {
    pub payroll: bool,
    pub missing_receipt: bool,
    pub missing_invoice: bool,
    pub receipt_mismatch: bool,
    /// Visible documents on the title, own and its settlements'.
    pub documents: i64,
    /// Visible documents on the title's own links.
    pub own_documents: i64,
    /// Any restricted document visibly linked to the title or its settlements.
    pub restricted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SettlementDocuments {
    pub documents: i64,
    pub receipt_missing: bool,
}

/// A settlement as the documents views show it, reversed ones included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementBrief {
    pub id: Uuid,
    pub title_id: Uuid,
    pub offset_id: Option<Uuid>,
    pub reversed: bool,
    /// `amount + interest - discount` (AC-44).
    pub net: i64,
    pub settled_on: NaiveDate,
}

/// A note of the fiscal projection (M5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiscalNote {
    pub invoice_id: Uuid,
    pub company_id: Uuid,
    pub access_key: Option<String>,
    pub direction: String,
    pub active: bool,
    pub operation: Option<String>,
    pub operation_id: Option<Uuid>,
    pub title_id: Option<Uuid>,
    pub version: i64,
    /// Fiscal purged the note: the projection row goes.
    pub purged: bool,
    /// Kept when `None` (an old event): never overwrites a stored date (ADR 0028 Delta 1 §5).
    pub issued_on: Option<chrono::NaiveDate>,
    /// The startup snapshot: competence is only marked, no money moves (Delta 2 §6).
    pub replay: bool,
    /// Only for the month close mark; not stored in the projection.
    pub number: Option<i64>,
    /// A test note never marks a month.
    pub homologation: bool,
    pub request_id: Option<uuid::Uuid>,
}

/// One proof of a refund, as its use case read it and as the commit must still find it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefundFile {
    pub document_id: Uuid,
    pub sha256: String,
    pub amount: Option<i64>,
}

/// What a settlement has of the proof that its money came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefundProof {
    Missing,
    /// Every one has the bytes of a document of the payment itself.
    OfThePayment,
    Attached(Vec<RefundFile>),
}

#[async_trait]
pub trait DocumentRepository: Send + Sync {
    async fn refund_proof(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<RefundProof, RepositoryError>;

    async fn targets(
        &self,
        company_id: Uuid,
        targets: &[LinkTarget],
    ) -> Result<Vec<TargetInfo>, RepositoryError>;

    async fn target_labels(
        &self,
        company_id: Uuid,
        targets: &[LinkTarget],
    ) -> Result<Vec<TargetLabel>, RepositoryError>;

    async fn views(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        hidden_partners: &[Uuid],
    ) -> Result<Vec<DocumentView>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &DocumentFilter,
        visibility: Visibility,
        hidden_partners: &[Uuid],
        page: &PageRequest,
    ) -> Result<(Vec<Uuid>, i64), RepositoryError>;

    /// Documents visibly linked to the title (own) and to its settlements.
    async fn of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Uuid>, RepositoryError>;

    /// Every settlement of a title, reversed ones included, in the order they were settled.
    async fn title_settlements(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<SettlementBrief>, RepositoryError>;

    async fn settlement_brief(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<Option<SettlementBrief>, RepositoryError>;

    async fn of_settlement(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<Vec<Uuid>, RepositoryError>;

    /// Not-purged documents matching by current bytes, access key or transaction id.
    async fn duplicates(
        &self,
        company_id: Uuid,
        query: &DuplicateQuery,
    ) -> Result<Vec<DuplicateMatch>, RepositoryError>;

    /// A not-purged document with the same current bytes visibly linked to every target; a
    /// Folha-restricted one only when `see_restricted` (S-1).
    async fn same_bytes(
        &self,
        company_id: Uuid,
        sha256: &str,
        targets: &[LinkTarget],
        see_restricted: bool,
        hidden_partners: &[Uuid],
    ) -> Result<Option<Uuid>, RepositoryError>;

    async fn by_access_key(
        &self,
        company_id: Uuid,
        access_key: &str,
        hidden_partners: &[Uuid],
    ) -> Result<Option<KeyHolder>, RepositoryError>;

    /// Whether a version was saved, waiting for a save of it still in flight (the `Unsaved`
    /// guard of a dropped request).
    async fn version_saved(
        &self,
        company_id: Uuid,
        version_id: Uuid,
    ) -> Result<bool, RepositoryError>;

    /// Audit records with no other change (`finance.document.conflict_detected`).
    async fn record(&self, actions: Vec<ActionPerformed>) -> Result<(), RepositoryError>;

    async fn idempotency(
        &self,
        company_id: Uuid,
        caller: IdempotencyCaller,
        key: Uuid,
    ) -> Result<Option<StoredIdempotency>, RepositoryError>;

    /// Locks the targets' titles in ascending id order, inserts the idempotency row first,
    /// re-checks the targets, the limit and the same bytes, and saves everything with the
    /// audit records.
    async fn create(
        &self,
        new: &NewDocument,
        idempotency: Option<&Idempotency>,
        actions: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError>;

    /// Locks the document (refusing a purged one), then the titles, and adds the links.
    async fn link(
        &self,
        company_id: Uuid,
        document_id: Uuid,
        links: &[DocumentLink],
        actions: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError>;

    /// Unlinks one link; when it was the last visible link of an `outro`, purges the
    /// document in the same transaction (its objects go after the commit).
    #[allow(clippy::too_many_arguments)]
    async fn unlink(
        &self,
        company_id: Uuid,
        document_id: Uuid,
        link_id: Uuid,
        unlinked_by: Uuid,
        unlinked_at: DateTime<Utc>,
        action: ActionPerformed,
        purge_action: &PurgeAction<'_>,
    ) -> Result<Option<Unlinked>, RepositoryError>;

    /// Saves edited fields and description under the document's `version`.
    async fn update(
        &self,
        document: &Document,
        expected_version: i64,
        satellite: Option<&Satellite>,
        action: ActionPerformed,
    ) -> Result<Saved, RepositoryError>;

    /// Stores a new current version, superseding the previous one, under `version`.
    async fn replace(
        &self,
        document: &Document,
        expected_version: i64,
        version: &DocumentVersion,
        satellite: Option<&Satellite>,
        idempotency: Option<&Idempotency>,
        actions: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError>;

    async fn versions(
        &self,
        company_id: Uuid,
        document_id: Uuid,
    ) -> Result<Vec<DocumentVersion>, RepositoryError>;

    /// `restricted` is read only without `sees_restricted`; with it, it is always false.
    async fn title_documents(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
        hidden_partners: &[Uuid],
        sees_restricted: bool,
    ) -> Result<HashMap<Uuid, TitleDocuments>, RepositoryError>;

    async fn settlement_documents(
        &self,
        company_id: Uuid,
        settlement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, SettlementDocuments>, RepositoryError>;

    /// Links of the title and of its settlements, for the hard title purge (M2).
    async fn links_of_title_tree(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<DocumentLink>, RepositoryError>;

    /// The purge job's selection (Decision 4, H2): keyset batches by id.
    /// `cutoff` is `retention::purgeable_through(today)`: documents dated on or before it are
    /// past their retention.
    async fn purge_candidates(
        &self,
        today: NaiveDate,
        cutoff: NaiveDate,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<(Uuid, Uuid)>, RepositoryError>;

    /// Locks with SKIP LOCKED, re-checks, marks purged and commits. `None` when skipped.
    async fn purge(
        &self,
        company_id: Uuid,
        document_id: Uuid,
        today: NaiveDate,
        cutoff: NaiveDate,
        purge_action: &PurgeAction<'_>,
    ) -> Result<Option<Vec<DocumentVersion>>, RepositoryError>;

    /// Purged versions whose objects are not deleted yet (the retry pass).
    async fn objects_pending(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<DocumentVersion>, RepositoryError>;

    async fn objects_deleted(&self, version_ids: &[Uuid]) -> Result<(), RepositoryError>;

    async fn sweep_idempotency(&self, before: DateTime<Utc>) -> Result<u64, RepositoryError>;

    /// Upserts the projection by version and fills `fiscal_invoice_id` on the finance note
    /// of the same key, under the per-key advisory lock (ADR 0018 DBA M6).
    async fn project_fiscal_note(&self, note: &FiscalNote) -> Result<bool, RepositoryError>;

    /// The active fiscal note holding the key in finance's projection.
    async fn fiscal_note_by_key(
        &self,
        company_id: Uuid,
        access_key: &str,
    ) -> Result<Option<Uuid>, RepositoryError>;

    /// The active fiscal notes that count for the title's "sem nota fiscal" (issued for its
    /// operation, or imported and linked to it): `(invoice_id, access_key)`.
    async fn title_fiscal_notes(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<(Uuid, Option<String>)>, RepositoryError>;

    /// The sale notes for barter offsets (Decision 3): sale id → [(invoice id, key)].
    async fn sale_notes(
        &self,
        company_id: Uuid,
        sale_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<(Uuid, Option<String>)>>, RepositoryError>;
}
