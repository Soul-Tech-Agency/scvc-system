use std::sync::Arc;

use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::photo::preview;
use shared_kernel::storage::{
    ByteStream, FileStorage, MediaType, OriginalName, StagedFile, StagedUploads, office_turn,
    office_type,
};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use tracing::Instrument;
use uuid::Uuid;

use super::precheck::{TASK_FILE, sender, task_file_key};
use super::{PERSONAL_FIELDS, TaskFilesResponse, delete_objects, file_state, respond};
use crate::application::repositories::traits::task_file_repository::{Added, TaskFileRepository};
use crate::application::usecases::labels::Lookups;
use crate::enterprise::entities::task_file::{MAX_FILES, NewTaskFile, TaskFile, limit_reached};
use crate::enterprise::value_objects::task_file_kind::refused;

pub struct AttachTaskFileRequest {
    pub task_id: Uuid,
    pub upload_id: Uuid,
    pub original_name: Option<OriginalName>,
}

pub struct AttachTaskFileResponse {
    pub files: TaskFilesResponse,
    pub already_attached: bool,
}

#[derive(Clone)]
pub struct AttachTaskFileUseCase {
    lookups: Lookups,
    files: Arc<dyn TaskFileRepository>,
    file_storage: Arc<dyn FileStorage>,
    uploads: Arc<dyn StagedUploads>,
}

fn single(bytes: Bytes) -> ByteStream {
    futures_util::stream::once(async move { Ok(bytes) }).boxed()
}

async fn read(staged: &mut StagedFile) -> Result<Bytes, UseCaseError> {
    let limit = TASK_FILE.max_bytes();
    let mut bytes = BytesMut::new();
    while let Some(chunk) = staged.body.next().await {
        bytes.extend_from_slice(&chunk?);
        if bytes.len() as u64 > limit {
            return Err(refused().into());
        }
    }
    Ok(bytes.freeze())
}

impl AttachTaskFileUseCase {
    pub fn new(
        lookups: Lookups,
        files: Arc<dyn TaskFileRepository>,
        file_storage: Arc<dyn FileStorage>,
        uploads: Arc<dyn StagedUploads>,
    ) -> Self {
        Self {
            lookups,
            files,
            file_storage,
            uploads,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AttachTaskFileRequest,
    ) -> Result<AttachTaskFileResponse, UseCaseError> {
        let uploaded_by = sender(&self.lookups, actor, request.task_id).await?;
        // A task of its own: a request dropped midway still ends in a file attached and its upload
        // settled, or in nothing stored and its upload given back.
        let (usecase, owner) = (self.clone(), actor.clone());
        let attaching = async move { usecase.claim_and_attach(&owner, request, uploaded_by).await };
        let (file, already_attached) = tokio::spawn(attaching.in_current_span())
            .await
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))??;
        Ok(AttachTaskFileResponse {
            files: respond(&self.lookups, actor, vec![file]).await?,
            already_attached,
        })
    }

    async fn claim_and_attach(
        &self,
        actor: &Actor,
        request: AttachTaskFileRequest,
        uploaded_by: Uuid,
    ) -> Result<(TaskFile, bool), UseCaseError> {
        let staged = self
            .uploads
            .claim(
                actor,
                request.upload_id,
                TASK_FILE,
                &task_file_key(request.task_id),
            )
            .await?;
        let claim = staged.claim;
        let attached = self.attach(actor, request, uploaded_by, staged).await;
        let ended = if attached.is_ok() {
            self.uploads.settle(&claim).await
        } else {
            self.uploads.release(&claim).await
        };
        if ended.is_err() {
            tracing::warn!(upload_id = %claim.upload_id, "the upload of a task's file was left claimed");
        }
        attached
    }

    async fn attach(
        &self,
        actor: &Actor,
        request: AttachTaskFileRequest,
        uploaded_by: Uuid,
        mut staged: StagedFile,
    ) -> Result<(TaskFile, bool), UseCaseError> {
        let (media, bytes) = if staged.media_type == MediaType::Zip {
            let turn = office_turn().await?;
            let bytes = read(&mut staged).await?;
            let media = office_type(&turn, bytes.clone()).await?;
            (media.ok_or_else(refused)?, bytes)
        } else {
            (staged.media_type, read(&mut staged).await?)
        };
        let file = TaskFile::new(NewTaskFile {
            company_id: actor.company_id(),
            task_id: request.task_id,
            media,
            size_bytes: bytes.len(),
            sha256: hex::encode(Sha256::digest(&bytes)),
            original_name: request.original_name,
            uploaded_by,
        })?;
        let kept = self.files.of_task(file.company_id, file.task_id).await?;
        if let Some(same) = kept.iter().find(|kept| kept.sha256 == file.sha256) {
            return Ok((same.clone(), true));
        }
        if kept.len() >= MAX_FILES {
            return Err(limit_reached().into());
        }
        if let Err(error) = self.store(&file, bytes).await {
            delete_objects(&*self.file_storage, &file).await;
            return Err(error);
        }
        self.save(actor, file).await
    }

    async fn store(&self, file: &TaskFile, bytes: Bytes) -> Result<(), UseCaseError> {
        if let Some(key) = file.preview_key() {
            let preview = preview(bytes.clone()).await?;
            self.file_storage
                .put(&key, single(Bytes::from(preview)))
                .await?;
        }
        self.file_storage.put(&file.key(), single(bytes)).await
    }

    async fn save(&self, actor: &Actor, file: TaskFile) -> Result<(TaskFile, bool), UseCaseError> {
        let action = ActionPerformed::new(actor, "tasks.task_file.send", "task_file", file.id)
            .after(file_state(&file))
            .personal_fields(PERSONAL_FIELDS);
        let refusal: UseCaseError = match self.files.add(&file, action).await {
            Ok(Added::Saved) => return Ok((file, false)),
            Ok(Added::Same(same)) => {
                delete_objects(&*self.file_storage, &file).await;
                return Ok((same, true));
            }
            Ok(Added::Full) => limit_reached().into(),
            Err(error) => match self
                .files
                .is_saved(file.company_id, file.task_id, file.id)
                .await
            {
                Ok(true) => return Ok((file, false)),
                Ok(false) => error.into(),
                Err(_) => {
                    tracing::warn!(
                        task_file_id = %file.id,
                        "could not tell whether a task's file was saved; its objects are kept"
                    );
                    return Err(error.into());
                }
            },
        };
        delete_objects(&*self.file_storage, &file).await;
        Err(refusal)
    }
}
