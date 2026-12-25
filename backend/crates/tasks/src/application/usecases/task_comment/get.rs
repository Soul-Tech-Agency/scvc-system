use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TimelineResponse, entry_of, respond};
use crate::application::repositories::traits::task_comment_repository::TaskCommentRepository;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::task::visible_task;
use crate::application::usecases::task_step::reachable_task;

pub struct GetTaskCommentRequest {
    pub task_id: Uuid,
    pub comment_id: Uuid,
}

pub struct GetTaskCommentUseCase {
    lookups: Lookups,
    comments: Arc<dyn TaskCommentRepository>,
}

impl GetTaskCommentUseCase {
    pub fn new(lookups: Lookups, comments: Arc<dyn TaskCommentRepository>) -> Self {
        Self { lookups, comments }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTaskCommentRequest,
    ) -> Result<TimelineResponse, UseCaseError> {
        if actor.user_id().is_some() {
            reachable_task(&self.lookups, actor, request.task_id).await?;
        } else {
            visible_task(&self.lookups, actor, request.task_id).await?;
        }
        let comment = self
            .comments
            .find(actor.company_id(), request.task_id, request.comment_id)
            .await?
            .ok_or(UseCaseError::NotFound("comment"))?;
        respond(&self.lookups, actor, vec![entry_of(comment)], false).await
    }
}
