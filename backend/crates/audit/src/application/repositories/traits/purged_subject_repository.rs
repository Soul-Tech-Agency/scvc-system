use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::PurgedSubject;

#[async_trait]
pub(crate) trait PurgedSubjectRepository: Send + Sync {
    async fn find(&self, ids: &[Uuid]) -> Result<Vec<PurgedSubject>, RepositoryError>;

    async fn record(&self, subject: &PurgedSubject) -> Result<PurgedSubject, RepositoryError>;

    async fn processed(&self, inbox: &InboxEntry) -> Result<bool, RepositoryError>;

    async fn finish(
        &self,
        inbox: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
