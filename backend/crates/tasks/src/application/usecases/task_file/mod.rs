pub mod attach;
pub mod get_file;
pub mod list;
pub mod precheck;
pub mod remove;

use serde_json::{Value, json};
use shared_kernel::storage::{FileStorage, OriginalName};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::task_file_repository::TaskFileRepository;
use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::entities::task_file::TaskFile;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::person_ref::PersonRef;

const PERSONAL_FIELDS: [&str; 1] = ["/original_name"];
const PERMISSION: &str = "task:update";

pub struct TaskFileView {
    pub file: TaskFile,
    /// Whether the caller may remove it.
    pub removable: bool,
}

pub struct TaskFilesResponse {
    pub data: Vec<TaskFileView>,
    pub labels: Labels,
}

fn file_state(file: &TaskFile) -> Value {
    json!({
        "task_id": file.task_id,
        "kind": file.kind.as_str(),
        "content_type": file.content_type,
        "size_bytes": file.size_bytes,
        "sha256": file.sha256,
        "original_name": file.original_name.as_ref().map(OriginalName::as_str),
        "uploaded_by": file.uploaded_by,
        "uploaded_at": file.uploaded_at,
        "removed_by": file.removal.map(|removal| removal.removed_by),
        "removed_at": file.removal.map(|removal| removal.removed_at),
    })
}

/// Who sent it, or `task:update`; the caller already reaches the task.
fn may_remove(actor: &Actor, file: &TaskFile) -> bool {
    actor.has(PERMISSION)
        || (actor.user_id() == Some(file.uploaded_by) && actor.scope_allows(PERMISSION))
}

async fn respond(
    lookups: &Lookups,
    actor: &Actor,
    files: Vec<TaskFile>,
) -> Result<TaskFilesResponse, UseCaseError> {
    let mut needs = Needs::default();
    for file in &files {
        needs.responsible(PersonRef::Member(file.uploaded_by));
    }
    let labels = lookups.labels(actor.company_id(), &needs, today()).await?;
    let data = files
        .into_iter()
        .map(|file| TaskFileView {
            removable: may_remove(actor, &file),
            file,
        })
        .collect();
    Ok(TaskFilesResponse { data, labels })
}

async fn found(
    files: &dyn TaskFileRepository,
    actor: &Actor,
    task_id: Uuid,
    id: Uuid,
) -> Result<TaskFile, UseCaseError> {
    files
        .of_task(actor.company_id(), task_id)
        .await?
        .into_iter()
        .find(|file| file.id == id)
        .ok_or(UseCaseError::NotFound("file"))
}

async fn delete_objects(storage: &dyn FileStorage, file: &TaskFile) {
    for key in std::iter::once(file.key()).chain(file.preview_key()) {
        if storage.delete(&key).await.is_err() {
            tracing::warn!(task_file_id = %file.id, "could not delete the object of a task's file");
        }
    }
}
