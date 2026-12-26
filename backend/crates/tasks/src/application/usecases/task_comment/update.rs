use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, TimelineResponse, comment_state, entry_of, may_correct, respond};
use crate::application::repositories::traits::task_comment_repository::TaskCommentRepository;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::task_step::{access, require};

pub struct UpdateTaskCommentRequest {
    pub task_id: Uuid,
    pub comment_id: Uuid,
    pub text: String,
    pub seen_text: Option<String>,
}

pub struct UpdateTaskCommentUseCase {
    lookups: Lookups,
    comments: Arc<dyn TaskCommentRepository>,
}

impl UpdateTaskCommentUseCase {
    pub fn new(lookups: Lookups, comments: Arc<dyn TaskCommentRepository>) -> Self {
        Self { lookups, comments }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTaskCommentRequest,
    ) -> Result<TimelineResponse, UseCaseError> {
        access(&self.lookups, actor, request.task_id).await?;
        let mut comment = self
            .comments
            .find(actor.company_id(), request.task_id, request.comment_id)
            .await?
            .ok_or(UseCaseError::NotFound("comment"))?;
        require(may_correct(actor, &comment))?;
        let before = comment_state(&comment);
        let stale = request.seen_text.is_some_and(|seen| seen != comment.text());
        if comment.correct(&request.text)? {
            if stale {
                return Err(RepositoryError::Conflict("task_comments".to_string()).into());
            }
            let action = ActionPerformed::new(
                actor,
                "tasks.task_comment.update",
                "task_comment",
                comment.id(),
            )
            .before(before)
            .after(comment_state(&comment))
            .personal_fields(PERSONAL_FIELDS);
            self.comments.update(&comment, action).await?;
        }
        respond(&self.lookups, actor, vec![entry_of(comment)], false).await
    }
}
