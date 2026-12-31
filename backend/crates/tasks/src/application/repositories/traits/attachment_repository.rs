use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::attachment::Attachment;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    Saved,
    /// The observation already has the same bytes in this attachment, which isn't removed.
    Same(Attachment),
    /// The observation already has the kind's limit.
    Full,
}

#[async_trait]
pub trait AttachmentRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        observation_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Attachment>, RepositoryError>;

    async fn of_observations(
        &self,
        company_id: Uuid,
        observation_ids: &[Uuid],
    ) -> Result<Vec<Attachment>, RepositoryError>;

    async fn is_saved(
        &self,
        company_id: Uuid,
        observation_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError>;

    async fn add(
        &self,
        attachment: &Attachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError>;

    /// As `add`, but the same bytes are looked for before the count, under the same lock.
    async fn add_once(
        &self,
        attachment: &Attachment,
        action: ActionPerformed,
    ) -> Result<Added, RepositoryError>;

    async fn mark_removed(
        &self,
        attachment: &Attachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
