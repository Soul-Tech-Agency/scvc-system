use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::guide::Guide;
use crate::enterprise::value_objects::competence::Competence;

pub const TITLE_LINKED: &str = "guide_titles_title_key";

#[async_trait]
pub trait GuideRepository: Send + Sync {
    async fn list(
        &self,
        company_id: Uuid,
        competence: Competence,
    ) -> Result<Vec<Guide>, RepositoryError>;

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Guide>, RepositoryError>;

    /// The titles, among `title_ids`, linked to a live guide.
    async fn linked_titles(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, RepositoryError>;

    async fn add(&self, guide: &Guide, action: &ActionPerformed) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        base_version: i64,
        guide: &Guide,
        by: Uuid,
        at: DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
