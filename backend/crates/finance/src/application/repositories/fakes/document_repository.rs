//! The in-memory store keeps no documents: the document use cases are tested against
//! Postgres (`infra/database/document_tests.rs`). This fake answers "none" so the other use
//! cases (titles, purges) run unchanged.
use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::document_repository::{
    DocumentFilter, DocumentRepository, DocumentView, DuplicateMatch, DuplicateQuery, FiscalNote,
    Idempotency, IdempotencyCaller, KeyHolder, NewDocument, PurgeAction, RefundProof, Saved,
    SettlementBrief, SettlementDocuments, StoredIdempotency, TargetInfo, TargetLabel,
    TitleDocuments, Unlinked, Visibility,
};
use crate::enterprise::entities::document::{
    Document, DocumentLink, DocumentVersion, LinkTarget, Satellite,
};

pub struct NoDocuments;

#[async_trait]
impl DocumentRepository for NoDocuments {
    async fn refund_proof(&self, _: Uuid, _: Uuid) -> Result<RefundProof, RepositoryError> {
        Ok(RefundProof::Missing)
    }

    async fn targets(&self, _: Uuid, _: &[LinkTarget]) -> Result<Vec<TargetInfo>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn target_labels(
        &self,
        _: Uuid,
        _: &[LinkTarget],
    ) -> Result<Vec<TargetLabel>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn views(
        &self,
        _: Uuid,
        _: &[Uuid],
        _: &[Uuid],
    ) -> Result<Vec<DocumentView>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn list(
        &self,
        _: Uuid,
        _: &DocumentFilter,
        _: Visibility,
        _: &[Uuid],
        _: &PageRequest,
    ) -> Result<(Vec<Uuid>, i64), RepositoryError> {
        Ok((Vec::new(), 0))
    }

    async fn of_title(&self, _: Uuid, _: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn title_settlements(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<SettlementBrief>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn settlement_brief(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<Option<SettlementBrief>, RepositoryError> {
        Ok(None)
    }

    async fn of_settlement(&self, _: Uuid, _: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn duplicates(
        &self,
        _: Uuid,
        _: &DuplicateQuery,
    ) -> Result<Vec<DuplicateMatch>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn same_bytes(
        &self,
        _: Uuid,
        _: &str,
        _: &[LinkTarget],
        _: bool,
        _: &[Uuid],
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(None)
    }

    async fn by_access_key(
        &self,
        _: Uuid,
        _: &str,
        _: &[Uuid],
    ) -> Result<Option<KeyHolder>, RepositoryError> {
        Ok(None)
    }

    async fn version_saved(&self, _: Uuid, _: Uuid) -> Result<bool, RepositoryError> {
        Ok(false)
    }

    async fn record(&self, _: Vec<ActionPerformed>) -> Result<(), RepositoryError> {
        Ok(())
    }

    async fn idempotency(
        &self,
        _: Uuid,
        _: IdempotencyCaller,
        _: Uuid,
    ) -> Result<Option<StoredIdempotency>, RepositoryError> {
        Ok(None)
    }

    async fn create(
        &self,
        _: &NewDocument,
        _: Option<&Idempotency>,
        _: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError> {
        Ok(Saved::DocumentGone)
    }

    async fn link(
        &self,
        _: Uuid,
        _: Uuid,
        _: &[DocumentLink],
        _: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError> {
        Ok(Saved::DocumentGone)
    }

    async fn unlink(
        &self,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: Uuid,
        _: DateTime<Utc>,
        _: ActionPerformed,
        _: &PurgeAction<'_>,
    ) -> Result<Option<Unlinked>, RepositoryError> {
        Ok(None)
    }

    async fn update(
        &self,
        _: &Document,
        _: i64,
        _: Option<&Satellite>,
        _: ActionPerformed,
    ) -> Result<Saved, RepositoryError> {
        Ok(Saved::DocumentGone)
    }

    async fn replace(
        &self,
        _: &Document,
        _: i64,
        _: &DocumentVersion,
        _: Option<&Satellite>,
        _: Option<&Idempotency>,
        _: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError> {
        Ok(Saved::DocumentGone)
    }

    async fn versions(&self, _: Uuid, _: Uuid) -> Result<Vec<DocumentVersion>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn title_documents(
        &self,
        _: Uuid,
        title_ids: &[Uuid],
        _: &[Uuid],
        _: bool,
    ) -> Result<HashMap<Uuid, TitleDocuments>, RepositoryError> {
        Ok(title_ids
            .iter()
            .map(|id| (*id, TitleDocuments::default()))
            .collect())
    }

    async fn settlement_documents(
        &self,
        _: Uuid,
        settlement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, SettlementDocuments>, RepositoryError> {
        Ok(settlement_ids
            .iter()
            .map(|id| (*id, SettlementDocuments::default()))
            .collect())
    }

    async fn links_of_title_tree(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<DocumentLink>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn purge_candidates(
        &self,
        _: NaiveDate,
        _: NaiveDate,
        _: Option<Uuid>,
        _: i64,
    ) -> Result<Vec<(Uuid, Uuid)>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn purge(
        &self,
        _: Uuid,
        _: Uuid,
        _: NaiveDate,
        _: NaiveDate,
        _: &PurgeAction<'_>,
    ) -> Result<Option<Vec<DocumentVersion>>, RepositoryError> {
        Ok(None)
    }

    async fn objects_pending(
        &self,
        _: Option<Uuid>,
        _: i64,
    ) -> Result<Vec<DocumentVersion>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn objects_deleted(&self, _: &[Uuid]) -> Result<(), RepositoryError> {
        Ok(())
    }

    async fn sweep_idempotency(&self, _: DateTime<Utc>) -> Result<u64, RepositoryError> {
        Ok(0)
    }

    async fn project_fiscal_note(&self, _: &FiscalNote) -> Result<bool, RepositoryError> {
        Ok(false)
    }

    async fn fiscal_note_by_key(&self, _: Uuid, _: &str) -> Result<Option<Uuid>, RepositoryError> {
        Ok(None)
    }

    async fn title_fiscal_notes(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<Vec<(Uuid, Option<String>)>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn sale_notes(
        &self,
        _: Uuid,
        _: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<(Uuid, Option<String>)>>, RepositoryError> {
        Ok(HashMap::new())
    }
}
