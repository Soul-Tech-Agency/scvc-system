use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TaskFilesResponse, respond};
use crate::application::repositories::traits::task_file_repository::TaskFileRepository;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::task_step::reachable_task;

pub struct ListTaskFilesRequest {
    pub task_id: Uuid,
}

pub struct ListTaskFilesUseCase {
    lookups: Lookups,
    files: Arc<dyn TaskFileRepository>,
}

impl ListTaskFilesUseCase {
    pub fn new(lookups: Lookups, files: Arc<dyn TaskFileRepository>) -> Self {
        Self { lookups, files }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTaskFilesRequest,
    ) -> Result<TaskFilesResponse, UseCaseError> {
        actor.caller().require_user()?;
        reachable_task(&self.lookups, actor, request.task_id).await?;
        let files = self
            .files
            .of_task(actor.company_id(), request.task_id)
            .await?;
        respond(&self.lookups, actor, files).await
    }
}
