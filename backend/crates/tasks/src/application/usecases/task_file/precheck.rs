use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::storage::{UploadPrecheck, UploadPurpose, UploadTargetKey, upload_member};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::task_file_repository::TaskFileRepository;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::task_step::{access, require};
use crate::enterprise::entities::task_file::{MAX_FILES, limit_reached};

pub const TASK_FILE: UploadPurpose = UploadPurpose::TasksTaskFile;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskFileTarget {
    task_id: Uuid,
}

/// The one place that builds the target's key: the precheck stores it and the route claims with it.
pub fn task_file_key(task_id: Uuid) -> UploadTargetKey {
    let canonical = json!({ "task_id": task_id }).to_string();
    UploadTargetKey(Sha256::digest(canonical).into())
}

/// Who sends a file to a task: a member who is responsible for it, or with `task:update`.
pub(super) async fn sender(
    lookups: &Lookups,
    actor: &Actor,
    task_id: Uuid,
) -> Result<Uuid, UseCaseError> {
    let user_id = upload_member(actor)?;
    require(access(lookups, actor, task_id).await?.works)?;
    Ok(user_id)
}

/// What `POST /tasks/{id}/files` checks before the file, for an upload being opened.
pub struct TaskFilePrecheck {
    lookups: Lookups,
    files: Arc<dyn TaskFileRepository>,
}

impl TaskFilePrecheck {
    pub fn new(lookups: Lookups, files: Arc<dyn TaskFileRepository>) -> Self {
        Self { lookups, files }
    }
}

#[async_trait]
impl UploadPrecheck for TaskFilePrecheck {
    async fn check(
        &self,
        actor: &Actor,
        target: &Value,
        size_bytes: u64,
    ) -> Result<UploadTargetKey, UseCaseError> {
        let target = TaskFileTarget::deserialize(target).map_err(|_| DomainError::Invalid {
            field: "target",
            message: "Não foi possível enviar o arquivo. Selecione o arquivo de novo.".to_string(),
        })?;
        sender(&self.lookups, actor, target.task_id).await?;
        TASK_FILE.check_declared_size(size_bytes)?;
        let files = self
            .files
            .of_task(actor.company_id(), target.task_id)
            .await?;
        if files.len() >= MAX_FILES {
            return Err(limit_reached().into());
        }
        Ok(task_file_key(target.task_id))
    }
}
