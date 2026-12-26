use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::storage::OriginalName;
use uuid::Uuid;

use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::task_comment::TaskComment;
use crate::enterprise::value_objects::task_file_kind::TaskFileKind;
use crate::enterprise::value_objects::task_status::TaskStatus;
use crate::enterprise::value_objects::timeline_kind::TimelineKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimelineItem {
    Comment(TaskComment),
    Observation(Box<Observation>),
    /// `recorded` is false for a task created before the events existed: nobody knows who did it.
    Created {
        by: Option<Uuid>,
        recorded: bool,
    },
    Status {
        from: TaskStatus,
        to: TaskStatus,
        by: Option<Uuid>,
    },
    /// `name` is `None` once the file was removed.
    FileAdded {
        kind: TaskFileKind,
        name: Option<OriginalName>,
        by: Uuid,
    },
    FileRemoved {
        kind: TaskFileKind,
        by: Uuid,
    },
    /// A conclusion made before the events existed: only its date is known.
    Concluded(NaiveDate),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineEntry {
    pub id: Uuid,
    pub at: DateTime<Utc>,
    pub item: TimelineItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelineCursor {
    pub at: DateTime<Utc>,
    pub kind: TimelineKind,
    pub id: Uuid,
}

impl TimelineEntry {
    pub fn kind(&self) -> TimelineKind {
        match self.item {
            TimelineItem::Comment(_) => TimelineKind::Comment,
            TimelineItem::Observation(_) => TimelineKind::Observation,
            TimelineItem::Created { .. } => TimelineKind::Created,
            TimelineItem::Status { .. } => TimelineKind::Status,
            TimelineItem::Concluded(_) => TimelineKind::Concluded,
            TimelineItem::FileAdded { .. } => TimelineKind::FileAdded,
            TimelineItem::FileRemoved { .. } => TimelineKind::FileRemoved,
        }
    }

    pub fn cursor(&self) -> TimelineCursor {
        TimelineCursor {
            at: self.at,
            kind: self.kind(),
            id: self.id,
        }
    }
}

#[async_trait]
pub trait TaskTimelineRepository: Send + Sync {
    /// The newest entries before `after`, at most `limit`.
    async fn page(
        &self,
        company_id: Uuid,
        task_id: Uuid,
        after: Option<TimelineCursor>,
        limit: i64,
    ) -> Result<Vec<TimelineEntry>, RepositoryError>;
}
