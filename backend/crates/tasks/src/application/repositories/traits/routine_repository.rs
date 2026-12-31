use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::routine::Routine;
use crate::enterprise::value_objects::person_ref::PersonRef;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoutineFilter {
    pub area_id: Option<Uuid>,
    pub sector_id: Option<Uuid>,
    pub responsible_of: Option<Vec<PersonRef>>,
    pub include_removed: bool,
}

#[async_trait]
pub trait RoutineRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Routine>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RoutineFilter,
        page: &PageRequest,
    ) -> Result<Page<Routine>, RepositoryError>;

    /// The companies with a routine not removed. The ones whose newest run is the oldest come
    /// first, so a run of the job that was cut goes on from where it stopped.
    async fn companies(&self) -> Result<Vec<Uuid>, RepositoryError>;

    /// The company's routines not removed.
    async fn active(&self, company_id: Uuid) -> Result<Vec<Routine>, RepositoryError>;
}
