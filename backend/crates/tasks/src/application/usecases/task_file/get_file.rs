use std::sync::Arc;

use shared_kernel::storage::{FileStorage, StoredFile};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::found;
use crate::application::repositories::traits::task_file_repository::TaskFileRepository;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::task_step::reachable_task;
use crate::enterprise::entities::task_file::TaskFile;

pub struct GetTaskFileRequest {
    pub task_id: Uuid,
    pub file_id: Uuid,
    pub preview: bool,
}

pub struct GetTaskFileResponse {
    pub data: TaskFile,
    pub task_number: i64,
    pub file: StoredFile,
}

pub struct GetTaskFileUseCase {
    lookups: Lookups,
    files: Arc<dyn TaskFileRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl GetTaskFileUseCase {
    pub fn new(
        lookups: Lookups,
        files: Arc<dyn TaskFileRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            lookups,
            files,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTaskFileRequest,
    ) -> Result<GetTaskFileResponse, UseCaseError> {
        actor.caller().require_user()?;
        let task = reachable_task(&self.lookups, actor, request.task_id).await?;
        let data = found(&*self.files, actor, request.task_id, request.file_id).await?;
        let key = if request.preview {
            data.preview_key().ok_or(UseCaseError::NotFound("file"))?
        } else {
            data.key()
        };
        let file = self
            .file_storage
            .get(&key)
            .await?
            .ok_or(UseCaseError::NotFound("file"))?;
        Ok(GetTaskFileResponse {
            data,
            task_number: task.number(),
            file,
        })
    }
}
