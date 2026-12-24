use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::run_document::RunDocument;

#[async_trait]
pub trait DocumentRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Document>, RepositoryError>;

    async fn run_documents(
        &self,
        company_id: Uuid,
        run_id: Uuid,
    ) -> Result<Vec<(RunDocument, Document)>, RepositoryError>;

    async fn attach(
        &self,
        document: &Document,
        link: &RunDocument,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    /// Attaches the document unless the run already has the same bytes, checked and written under
    /// the run's lock. Answers the one already attached, or `None` when this one was.
    async fn attach_once(
        &self,
        document: &Document,
        link: &RunDocument,
        action: &ActionPerformed,
    ) -> Result<Option<(RunDocument, Document)>, RepositoryError>;

    async fn detach(
        &self,
        link: &RunDocument,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
