use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::Document;
use uuid::Uuid;

use crate::enterprise::entities::partner::Partner;
use crate::enterprise::entities::partner_document::PartnerDocument;
use crate::enterprise::entities::partner_documents::DocumentMirror;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentSummary {
    pub count: i64,
    pub matched: Option<PartnerDocument>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentWriteKind<'a> {
    Insert,
    Update,
    /// An update of the number, with the removed document that keeps the one of before.
    Renumber(&'a PartnerDocument),
}

pub struct DocumentsWrite<'a> {
    pub partner: &'a Partner,
    pub seen: Vec<(Uuid, i64)>,
    pub mirror: &'a DocumentMirror,
    pub document: &'a PartnerDocument,
    pub kind: DocumentWriteKind<'a>,
    pub action: &'a ActionPerformed,
}

#[async_trait]
pub trait PartnerDocumentRepository: Send + Sync {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerDocument>, RepositoryError>;

    async fn list_by_partner(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        include_removed: bool,
    ) -> Result<Vec<PartnerDocument>, RepositoryError>;

    async fn summaries(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
        document_prefix: Option<&str>,
    ) -> Result<HashMap<Uuid, DocumentSummary>, RepositoryError>;

    async fn holder(
        &self,
        company_id: Uuid,
        document: &Document,
        except_partner: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError>;

    async fn write(&self, write: DocumentsWrite<'_>) -> Result<(), RepositoryError>;
}
