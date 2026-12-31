use std::collections::HashSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::run_situation::RunSituation;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineRunFilter {
    pub today: NaiveDate,
    pub routine_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub situation: Option<RunSituation>,
    pub responsible_of: Option<Vec<PersonRef>>,
}

#[async_trait]
pub trait RoutineRunRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<RoutineRun>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<RoutineRun>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RoutineRunFilter,
        page: &PageRequest,
    ) -> Result<Page<RoutineRun>, RepositoryError>;

    /// Every run of the day, by title.
    async fn on_day(
        &self,
        company_id: Uuid,
        day: NaiveDate,
    ) -> Result<Vec<RoutineRun>, RepositoryError>;

    /// The runs already made of the days from `from` on: each one's routine and day.
    async fn made(
        &self,
        company_id: Uuid,
        from: NaiveDate,
    ) -> Result<HashSet<(Uuid, NaiveDate)>, RepositoryError>;
}
