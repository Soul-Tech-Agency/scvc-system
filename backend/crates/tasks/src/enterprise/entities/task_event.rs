use chrono::{DateTime, Utc};
use shared_kernel::now;
use uuid::Uuid;

use crate::enterprise::entities::task::Task;
use crate::enterprise::value_objects::task_status::TaskStatus;

/// A task's creation (`from` is `None`) or a change of its status; never changed or removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEvent {
    pub id: Uuid,
    pub company_id: Uuid,
    pub task_id: Uuid,
    pub from: Option<TaskStatus>,
    pub to: TaskStatus,
    /// `None` for an integration key.
    pub changed_by: Option<Uuid>,
    pub changed_at: DateTime<Utc>,
}

impl TaskEvent {
    pub fn created(task: &Task, changed_by: Option<Uuid>) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id: task.company_id(),
            task_id: task.id(),
            from: None,
            to: task.status(),
            changed_by,
            changed_at: task.created_at(),
        }
    }

    pub fn changed(from: TaskStatus, task: &Task, changed_by: Option<Uuid>) -> Self {
        Self {
            from: Some(from),
            changed_at: now(),
            ..Self::created(task, changed_by)
        }
    }
}
