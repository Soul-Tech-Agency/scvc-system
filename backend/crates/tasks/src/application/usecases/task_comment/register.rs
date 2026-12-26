use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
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
    pub retry: Option<RequestKey>,
}

pub struct RegisterTaskCommentResponse {
    pub entry: TimelineResponse,
    pub replayed: bool,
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
    ) -> Result<RegisterTaskCommentResponse, UseCaseError> {
        let access = access(&self.lookups, actor, request.task_id).await?;
        require(access.works)?;
        let attempt = request
            .retry
            .map(|retry| Attempt::new(actor, retry))
            .transpose()?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.comments.saved_by(attempt),
            self.save(
                actor,
                request.task_id,
                &request.text,
                access.user_id,
                attempt.as_ref(),
            ),
        )
        .await?;
        let (comment, replayed) = match outcome {
            Outcome::Saved(comment) => (comment, false),
            Outcome::Replayed(id) => {
                let comment = self
                    .comments
                    .find(actor.company_id(), request.task_id, id)
                    .await?
                    .ok_or(UseCaseError::NotFound("comment"))?;
                (comment, true)
            }
        };
        let entry = respond(&self.lookups, actor, vec![entry_of(comment)], false).await?;
        Ok(RegisterTaskCommentResponse { entry, replayed })
    }

    async fn save(
        &self,
        actor: &Actor,
        task_id: Uuid,
        text: &str,
        author_id: Uuid,
        attempt: Option<&Attempt>,
    ) -> Result<TaskComment, UseCaseError> {
        let comment = TaskComment::new(actor.company_id(), task_id, text, author_id)?;
        let action = ActionPerformed::new(
            actor,
            "tasks.task_comment.register",
            "task_comment",
            comment.id(),
        )
        .after(comment_state(&comment))
        .personal_fields(PERSONAL_FIELDS);
        self.comments.add(&comment, action, attempt).await?;
        Ok(comment)
    }
}
