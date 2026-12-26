use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, delete_objects, file_state, found, may_remove};
use crate::application::repositories::traits::task_file_repository::TaskFileRepository;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::task_step::{access, require};

pub struct RemoveTaskFileRequest {
    pub task_id: Uuid,
    pub file_id: Uuid,
}

pub struct RemoveTaskFileUseCase {
    lookups: Lookups,
    files: Arc<dyn TaskFileRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl RemoveTaskFileUseCase {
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
        request: RemoveTaskFileRequest,
    ) -> Result<(), UseCaseError> {
        let access = access(&self.lookups, actor, request.task_id).await?;
        let mut file = found(&*self.files, actor, request.task_id, request.file_id).await?;
        require(may_remove(actor, &file))?;
        let before = file_state(&file);
        file.remove(access.user_id);
        let action = ActionPerformed::new(actor, "tasks.task_file.remove", "task_file", file.id)
            .before(before)
            .after(file_state(&file))
            .personal_fields(PERSONAL_FIELDS);
        if !self.files.mark_removed(&file, action).await? {
            return Err(UseCaseError::NotFound("file"));
        }
        delete_objects(&*self.file_storage, &file).await;
        Ok(())
    }
}
