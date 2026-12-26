use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::template_image::TemplateImage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    Saved,
    /// The company already has this very image, with this name and purpose.
    Same(TemplateImage),
    Full,
}

#[async_trait]
pub trait ImageRepository: Send + Sync {
    async fn count(&self, company_id: Uuid) -> Result<i64, RepositoryError>;

    /// Waits for an `add` of the company still under way.
    async fn is_saved(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    async fn add(
        &self,
        image: &TemplateImage,
        action: &ActionPerformed,
    ) -> Result<Added, RepositoryError>;
}
