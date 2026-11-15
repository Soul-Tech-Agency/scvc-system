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

    async fn detach(
        &self,
        link: &RunDocument,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
