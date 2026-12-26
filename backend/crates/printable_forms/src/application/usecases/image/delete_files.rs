use std::sync::Arc;

use shared_kernel::UseCaseError;
use shared_kernel::storage::FileStorage;
use uuid::Uuid;

use super::image_keys;

/// Deletes the files of an image already deleted. A missing file counts as deleted, so the event
/// can come twice.
pub struct DeleteImageFilesUseCase {
    file_storage: Arc<dyn FileStorage>,
}

impl DeleteImageFilesUseCase {
    pub fn new(file_storage: Arc<dyn FileStorage>) -> Self {
        Self { file_storage }
    }

    pub async fn handle(&self, company_id: Uuid, file_id: Uuid) -> Result<(), UseCaseError> {
        for key in image_keys(company_id, file_id) {
            self.file_storage.delete(&key).await?;
        }
        Ok(())
    }
}
