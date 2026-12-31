//! Repositories whose connection is lost right after the COMMIT: the row is saved and the save
//! answers an error.
use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::contract_attachment_repository::{
    AttachmentAdded, AttachmentRemoved, ContractAttachmentRepository,
};
use crate::application::repositories::traits::document_repository::*;
use crate::enterprise::entities::contract_attachment::ContractAttachment;
use crate::enterprise::entities::document::{
    Document, DocumentLink, DocumentVersion, LinkTarget, Satellite,
};

fn lost() -> RepositoryError {
    RepositoryError::Unexpected("the connection was lost".into())
}

pub struct LostAttachmentAnswer(pub Arc<dyn ContractAttachmentRepository>);

#[async_trait]
impl ContractAttachmentRepository for LostAttachmentAnswer {
    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractAttachment>, RepositoryError> {
        self.0.of_contracts(company_id, contract_ids).await
    }

    async fn is_saved(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        self.0.is_saved(company_id, contract_id, id).await
    }

    async fn add(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
    ) -> Result<AttachmentAdded, RepositoryError> {
        self.0.add(attachment, action).await?;
        Err(RepositoryError::Unexpected(
            "the connection was lost".into(),
        ))
    }

    async fn mark_removed(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
        even_closed: bool,
    ) -> Result<AttachmentRemoved, RepositoryError> {
        self.0.mark_removed(attachment, action, even_closed).await
    }
}

pub struct LostDocumentAnswer(pub Arc<dyn DocumentRepository>);

#[async_trait]
impl DocumentRepository for LostDocumentAnswer {
    async fn refund_proof(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<RefundProof, RepositoryError> {
        self.0.refund_proof(company_id, settlement_id).await
    }

    async fn targets(
        &self,
        company_id: Uuid,
        targets: &[LinkTarget],
    ) -> Result<Vec<TargetInfo>, RepositoryError> {
        self.0.targets(company_id, targets).await
    }

    async fn target_labels(
        &self,
        company_id: Uuid,
        targets: &[LinkTarget],
    ) -> Result<Vec<TargetLabel>, RepositoryError> {
        self.0.target_labels(company_id, targets).await
    }

    async fn views(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        hidden_partners: &[Uuid],
    ) -> Result<Vec<DocumentView>, RepositoryError> {
        self.0.views(company_id, ids, hidden_partners).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &DocumentFilter,
        visibility: Visibility,
        hidden_partners: &[Uuid],
        page: &PageRequest,
    ) -> Result<(Vec<Uuid>, i64), RepositoryError> {
        self.0
            .list(company_id, filter, visibility, hidden_partners, page)
            .await
    }

    async fn of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        self.0.of_title(company_id, title_id).await
    }

    async fn title_settlements(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<SettlementBrief>, RepositoryError> {
        self.0.title_settlements(company_id, title_id).await
    }

    async fn settlement_brief(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<Option<SettlementBrief>, RepositoryError> {
        self.0.settlement_brief(company_id, settlement_id).await
    }

    async fn of_settlement(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        self.0.of_settlement(company_id, settlement_id).await
    }

    async fn duplicates(
        &self,
        company_id: Uuid,
        query: &DuplicateQuery,
    ) -> Result<Vec<DuplicateMatch>, RepositoryError> {
        self.0.duplicates(company_id, query).await
    }

    async fn same_bytes(
        &self,
        company_id: Uuid,
        sha256: &str,
        targets: &[LinkTarget],
        see_restricted: bool,
        hidden_partners: &[Uuid],
    ) -> Result<Option<Uuid>, RepositoryError> {
        self.0
            .same_bytes(company_id, sha256, targets, see_restricted, hidden_partners)
            .await
    }

    async fn by_access_key(
        &self,
        company_id: Uuid,
        access_key: &str,
        hidden_partners: &[Uuid],
    ) -> Result<Option<KeyHolder>, RepositoryError> {
        self.0
            .by_access_key(company_id, access_key, hidden_partners)
            .await
    }

    async fn version_saved(
        &self,
        company_id: Uuid,
        version_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        self.0.version_saved(company_id, version_id).await
    }

    async fn record(&self, actions: Vec<ActionPerformed>) -> Result<(), RepositoryError> {
        self.0.record(actions).await
    }

    async fn idempotency(
        &self,
        company_id: Uuid,
        caller: IdempotencyCaller,
        key: Uuid,
    ) -> Result<Option<StoredIdempotency>, RepositoryError> {
        self.0.idempotency(company_id, caller, key).await
    }

    async fn create(
        &self,
        new: &NewDocument,
        idempotency: Option<&Idempotency>,
        actions: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError> {
        self.0.create(new, idempotency, actions).await?;
        Err(lost())
    }

    async fn link(
        &self,
        company_id: Uuid,
        document_id: Uuid,
        links: &[DocumentLink],
        actions: Vec<ActionPerformed>,
    ) -> Result<Saved, RepositoryError> {
        self.0.link(company_id, document_id, links, actions).await
    }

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
    ) -> Result<Option<Unlinked>, RepositoryError> {
        self.0
            .unlink(
                company_id,
                document_id,
                link_id,
                unlinked_by,
                unlinked_at,
                action,
                purge_action,
            )
            .await
    }

    async fn update(
        &self,
        document: &Document,
        expected_version: i64,
        satellite: Option<&Satellite>,
        action: ActionPerformed,
    ) -> Result<Saved, RepositoryError> {
        self.0
            .update(document, expected_version, satellite, action)
            .await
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
        self.0
            .replace(
                document,
                expected_version,
                version,
                satellite,
                idempotency,
                actions,
            )
            .await?;
        Err(lost())
    }

    async fn versions(
        &self,
        company_id: Uuid,
        document_id: Uuid,
    ) -> Result<Vec<DocumentVersion>, RepositoryError> {
        self.0.versions(company_id, document_id).await
    }

    async fn title_documents(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
        hidden_partners: &[Uuid],
        sees_restricted: bool,
    ) -> Result<HashMap<Uuid, TitleDocuments>, RepositoryError> {
        self.0
            .title_documents(company_id, title_ids, hidden_partners, sees_restricted)
            .await
    }

    async fn settlement_documents(
        &self,
        company_id: Uuid,
        settlement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, SettlementDocuments>, RepositoryError> {
        self.0
            .settlement_documents(company_id, settlement_ids)
            .await
    }

    async fn links_of_title_tree(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<DocumentLink>, RepositoryError> {
        self.0.links_of_title_tree(company_id, title_id).await
    }

    async fn purge_candidates(
        &self,
        today: NaiveDate,
        cutoff: NaiveDate,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<(Uuid, Uuid)>, RepositoryError> {
        self.0.purge_candidates(today, cutoff, after, limit).await
    }

    async fn purge(
        &self,
        company_id: Uuid,
        document_id: Uuid,
        today: NaiveDate,
        cutoff: NaiveDate,
        purge_action: &PurgeAction<'_>,
    ) -> Result<Option<Vec<DocumentVersion>>, RepositoryError> {
        self.0
            .purge(company_id, document_id, today, cutoff, purge_action)
            .await
    }

    async fn objects_pending(
        &self,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<DocumentVersion>, RepositoryError> {
        self.0.objects_pending(after, limit).await
    }

    async fn objects_deleted(&self, version_ids: &[Uuid]) -> Result<(), RepositoryError> {
        self.0.objects_deleted(version_ids).await
    }

    async fn sweep_idempotency(&self, before: DateTime<Utc>) -> Result<u64, RepositoryError> {
        self.0.sweep_idempotency(before).await
    }

    async fn project_fiscal_note(&self, note: &FiscalNote) -> Result<bool, RepositoryError> {
        self.0.project_fiscal_note(note).await
    }

    async fn fiscal_note_by_key(
        &self,
        company_id: Uuid,
        access_key: &str,
    ) -> Result<Option<Uuid>, RepositoryError> {
        self.0.fiscal_note_by_key(company_id, access_key).await
    }

    async fn title_fiscal_notes(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<(Uuid, Option<String>)>, RepositoryError> {
        self.0.title_fiscal_notes(company_id, title_id).await
    }

    async fn sale_notes(
        &self,
        company_id: Uuid,
        sale_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<(Uuid, Option<String>)>>, RepositoryError> {
        self.0.sale_notes(company_id, sale_ids).await
    }
}
