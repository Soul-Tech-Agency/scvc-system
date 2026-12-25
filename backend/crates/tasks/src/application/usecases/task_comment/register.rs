use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, TimelineResponse, comment_state, entry_of, respond};
use crate::application::repositories::traits::task_comment_repository::TaskCommentRepository;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::task_step::{access, require};
use crate::enterprise::entities::task_comment::TaskComment;

pub struct RegisterTaskCommentRequest {
    pub task_id: Uuid,
    pub text: String,
}

pub struct RegisterTaskCommentUseCase {
    lookups: Lookups,
    comments: Arc<dyn TaskCommentRepository>,
}

impl RegisterTaskCommentUseCase {
    pub fn new(lookups: Lookups, comments: Arc<dyn TaskCommentRepository>) -> Self {
        Self { lookups, comments }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTaskCommentRequest,
    ) -> Result<TimelineResponse, UseCaseError> {
        let access = access(&self.lookups, actor, request.task_id).await?;
        require(access.works)?;
        let comment = TaskComment::new(
            actor.company_id(),
            request.task_id,
            &request.text,
            access.user_id,
        )?;
        let action = ActionPerformed::new(
            actor,
            "tasks.task_comment.register",
            "task_comment",
            comment.id(),
        )
        .after(comment_state(&comment))
        .personal_fields(PERSONAL_FIELDS);
        self.comments.add(&comment, action).await?;
        respond(&self.lookups, actor, vec![entry_of(comment)], false).await
    }
}
