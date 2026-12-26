use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::print_image::ImagePurpose;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::template_image::TemplateImage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    Saved,
    /// The company already has this very image, with this name and purpose.
    Same(TemplateImage),
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deletion {
    Deleted,
    InUse,
    NotFound,
}

pub type MakeDeletion<'a> =
    &'a (dyn Fn(&TemplateImage) -> (ActionPerformed, EventEnvelope) + Send + Sync);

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

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TemplateImage>, RepositoryError>;

    /// The ones of the company among these ids.
    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<TemplateImage>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        purpose: Option<ImagePurpose>,
        page: &PageRequest,
    ) -> Result<Page<TemplateImage>, RepositoryError>;

    /// Deletes an image that no version of any template of the company uses.
    async fn delete(
        &self,
        company_id: Uuid,
        id: Uuid,
        make: MakeDeletion<'_>,
    ) -> Result<Deletion, RepositoryError>;
}
