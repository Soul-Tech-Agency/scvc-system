use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::task_situation::TaskSituation;
use crate::enterprise::value_objects::task_status::TaskStatus;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskFilter {
    pub today: NaiveDate,
    pub statuses: Vec<TaskStatus>,
    pub situation: Option<TaskSituation>,
    pub area_id: Option<Uuid>,
    pub sector_id: Option<Uuid>,
    pub responsible_id: Option<Uuid>,
    pub requester_id: Option<Uuid>,
    pub priority: Option<Priority>,
    pub any_responsible_of: Option<Vec<Uuid>>,
    pub created_from: Option<NaiveDate>,
    pub created_to: Option<NaiveDate>,
    pub search: Option<String>,
}

impl TaskFilter {
    pub fn on(today: NaiveDate) -> Self {
        Self {
            today,
            statuses: Vec::new(),
            situation: None,
            area_id: None,
            sector_id: None,
            responsible_id: None,
            requester_id: None,
            priority: None,
            any_responsible_of: None,
            created_from: None,
            created_to: None,
            search: None,
        }
    }
}

#[async_trait]
pub trait TaskRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Task>, RepositoryError>;

    async fn find_many(&self, company_id: Uuid, ids: &[Uuid])
    -> Result<Vec<Task>, RepositoryError>;

    async fn next_number(&self, company_id: Uuid) -> Result<i64, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TaskFilter,
        page: &PageRequest,
    ) -> Result<Page<Task>, RepositoryError>;

    async fn list_mine(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Task>, RepositoryError>;

    async fn responsible_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError>;

    async fn for_month(
        &self,
        company_id: Uuid,
        first_day: NaiveDate,
        next_first_day: NaiveDate,
    ) -> Result<Vec<Task>, RepositoryError>;

    async fn opened_by(
        &self,
        company_id: Uuid,
        observation_ids: &[Uuid],
    ) -> Result<Vec<Task>, RepositoryError>;
}
