use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::observation::Observation;
use crate::enterprise::value_objects::observation_situation::ObservationSituation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordKind {
    Inspection,
    Task,
    RoutineRun,
}

impl RecordKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            RecordKind::Inspection => "inspection",
            RecordKind::Task => "task",
            RecordKind::RoutineRun => "routine_run",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObservationFilter {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub area_id: Option<Uuid>,
    pub sector_id: Option<Uuid>,
    pub situations: Vec<ObservationSituation>,
    pub author_id: Option<Uuid>,
    pub task_id: Option<Uuid>,
    pub routine_run_id: Option<Uuid>,
    pub record_of: Option<RecordKind>,
}

#[async_trait]
pub trait ObservationRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Observation>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ObservationFilter,
        page: &PageRequest,
    ) -> Result<Page<Observation>, RepositoryError>;

    async fn on_day(
        &self,
        company_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<Observation>, RepositoryError>;

    async fn last_observed(
        &self,
        company_id: Uuid,
        until: NaiveDate,
    ) -> Result<HashMap<Uuid, NaiveDate>, RepositoryError>;
}
