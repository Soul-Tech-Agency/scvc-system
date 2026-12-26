use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TimelineResponse, respond};
use crate::application::repositories::traits::task_timeline_repository::{
    TaskTimelineRepository, TimelineCursor, TimelineItem,
};
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::task::visible_task;

pub struct GetTaskTimelineRequest {
    pub task_id: Uuid,
    pub after: Option<TimelineCursor>,
    pub limit: usize,
}

pub struct GetTaskTimelineUseCase {
    lookups: Lookups,
    timeline: Arc<dyn TaskTimelineRepository>,
}

impl GetTaskTimelineUseCase {
    pub fn new(lookups: Lookups, timeline: Arc<dyn TaskTimelineRepository>) -> Self {
        Self { lookups, timeline }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTaskTimelineRequest,
    ) -> Result<TimelineResponse, UseCaseError> {
        visible_task(&self.lookups, actor, request.task_id).await?;
        let one_more = i64::try_from(request.limit + 1).unwrap_or(i64::MAX);
        let mut entries = self
            .timeline
            .page(actor.company_id(), request.task_id, request.after, one_more)
            .await?;
        let more = entries.len() > request.limit;
        entries.truncate(request.limit);
        if actor.caller().assistant_connection_id().is_some() {
            for entry in &mut entries {
                if let TimelineItem::FileAdded { name, .. } = &mut entry.item {
                    *name = None;
                }
            }
        }
        respond(&self.lookups, actor, entries, more).await
    }
}
