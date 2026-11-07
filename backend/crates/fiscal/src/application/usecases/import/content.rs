use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{FILE_ENTITY, ImportDeps, own_batch, staged_bytes};
use crate::enterprise::value_objects::import::ImportMedia;

pub struct ImportFileContent {
    pub content_type: &'static str,
    pub file_name: String,
    pub bytes: Vec<u8>,
}

pub struct ImportFileContentUseCase {
    deps: Arc<ImportDeps>,
}

impl ImportFileContentUseCase {
    pub fn new(deps: Arc<ImportDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        id: Uuid,
        file_id: Uuid,
    ) -> Result<ImportFileContent, UseCaseError> {
        let batch = own_batch(&self.deps, actor, id).await?;
        let row = self
            .deps
            .imports
            .rows(actor.company_id(), batch.id)
            .await?
            .into_iter()
            .find(|row| row.id == file_id && row.is_listed())
            .ok_or(UseCaseError::NotFound(FILE_ENTITY))?;
        let (content_type, extension) = match row.media {
            ImportMedia::Xml => ("application/xml", "xml"),
            ImportMedia::Pdf => ("application/pdf", "pdf"),
            ImportMedia::Zip | ImportMedia::Other => {
                return Err(UseCaseError::NotFound(FILE_ENTITY));
            }
        };
        let bytes = staged_bytes(self.deps.storage.as_ref(), &row)
            .await?
            .ok_or(UseCaseError::NotFound(FILE_ENTITY))?;
        Ok(ImportFileContent {
            content_type,
            file_name: format!("{}.{extension}", row.id),
            bytes,
        })
    }
}
