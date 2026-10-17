use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::sector::Sector;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SectorFilter {
    pub area_id: Option<Uuid>,
    pub search: Option<String>,
    pub include_removed: bool,
}

#[async_trait]
pub trait SectorRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Sector>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Sector>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SectorFilter,
        page: &PageRequest,
    ) -> Result<Page<Sector>, RepositoryError>;

    async fn active(&self, company_id: Uuid) -> Result<Vec<Sector>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn has_active_in_area(
        &self,
        company_id: Uuid,
        area_id: Uuid,
    ) -> Result<bool, RepositoryError>;
}
