use std::collections::HashSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::person_ref::{Me, PersonRef};
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::task_situation::TaskSituation;
use crate::enterprise::value_objects::task_status::TaskStatus;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskFilter {
    pub today: NaiveDate,
    pub statuses: Vec<TaskStatus>,
    pub situation: Option<TaskSituation>,
    pub area_id: Option<Uuid>,
    pub without_area: bool,
    pub sector_id: Option<Uuid>,
    pub responsible_of: Option<Vec<PersonRef>>,
    pub requester_id: Option<Uuid>,
    pub priority: Option<Priority>,
    pub any_responsible_of: Option<Vec<PersonRef>>,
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
            without_area: false,
            sector_id: None,
            responsible_of: None,
            requester_id: None,
            priority: None,
            any_responsible_of: None,
            created_from: None,
            created_to: None,
            search: None,
        }
    }
}

/// What the open tasks of one person ask of him; `total` counts each task once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TaskNotice {
    pub new: i64,
    pub due_today: i64,
    pub overdue: i64,
    pub total: i64,
}

#[async_trait]
pub trait TaskRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Task>, RepositoryError>;

    async fn find_many(&self, company_id: Uuid, ids: &[Uuid])
    -> Result<Vec<Task>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TaskFilter,
        page: &PageRequest,
    ) -> Result<Page<Task>, RepositoryError>;

    async fn list_mine(
        &self,
        company_id: Uuid,
        me: &Me,
        page: &PageRequest,
    ) -> Result<Page<Task>, RepositoryError>;

    async fn responsibles(&self, company_id: Uuid) -> Result<Vec<PersonRef>, RepositoryError>;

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

    async fn notice(
        &self,
        company_id: Uuid,
        me: &Me,
        today: NaiveDate,
    ) -> Result<TaskNotice, RepositoryError>;

    /// The open tasks among `ids` that someone else gave him and he hasn't opened yet.
    async fn new_among(
        &self,
        company_id: Uuid,
        me: &Me,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError>;

    /// Marks his own place among the responsibles; writes nothing when there is nothing new.
    async fn mark_seen(
        &self,
        company_id: Uuid,
        id: Uuid,
        me: &Me,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
