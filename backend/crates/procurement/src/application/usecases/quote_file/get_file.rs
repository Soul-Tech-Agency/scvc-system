use std::sync::Arc;

use shared_kernel::storage::{FileStorage, StoredFile, upload_member};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{QuoteFiles, SEES};
use crate::enterprise::entities::quote_file::QuoteFile;
use crate::enterprise::value_objects::request_number::RequestNumber;

pub struct GetQuoteFileRequest {
    pub request_id: Uuid,
    pub quote_id: Uuid,
    pub file_id: Uuid,
    pub preview: bool,
}

pub struct GetQuoteFileResponse {
    pub data: QuoteFile,
    pub request_number: RequestNumber,
    pub file: StoredFile,
}

pub struct GetQuoteFileUseCase {
    quotes: QuoteFiles,
    file_storage: Arc<dyn FileStorage>,
}

impl GetQuoteFileUseCase {
    pub fn new(quotes: QuoteFiles, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            quotes,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetQuoteFileRequest,
    ) -> Result<GetQuoteFileResponse, UseCaseError> {
        upload_member(actor)?;
        let purchase_request = self
            .quotes
            .reach(actor, &SEES, request.request_id, request.quote_id)
            .await?;
        let data = self
            .quotes
            .found(actor, request.quote_id, request.file_id)
            .await?;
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
        Ok(GetQuoteFileResponse {
            data,
            request_number: purchase_request.number(),
            file,
        })
    }
}
