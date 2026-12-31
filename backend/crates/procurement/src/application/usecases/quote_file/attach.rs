use std::sync::Arc;

use bytes::Bytes;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::photo::preview;
use shared_kernel::storage::{
    ByteStream, FileStorage, OriginalName, StagedFile, StagedUploads, read_record_file,
};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use tracing::Instrument;
use uuid::Uuid;

use super::precheck::{QUOTE_FILE, quote_file_key, sender};
use super::{PERSONAL_FIELDS, PRICES, QuoteFiles, QuoteFilesResponse, delete_objects, file_state};
use crate::application::repositories::traits::quote_file_repository::Added;
use crate::enterprise::entities::quote_file::{MAX_FILES, NewQuoteFile, QuoteFile, limit_reached};

pub struct AttachQuoteFileRequest {
    pub request_id: Uuid,
    pub quote_id: Uuid,
    pub upload_id: Uuid,
    pub original_name: Option<OriginalName>,
}

pub struct AttachQuoteFileResponse {
    pub files: QuoteFilesResponse,
    pub already_attached: bool,
}

#[derive(Clone)]
pub struct AttachQuoteFileUseCase {
    quotes: QuoteFiles,
    file_storage: Arc<dyn FileStorage>,
    uploads: Arc<dyn StagedUploads>,
}

fn single(bytes: Bytes) -> ByteStream {
    futures_util::stream::once(async move { Ok(bytes) }).boxed()
}

impl AttachQuoteFileUseCase {
    pub fn new(
        quotes: QuoteFiles,
        file_storage: Arc<dyn FileStorage>,
        uploads: Arc<dyn StagedUploads>,
    ) -> Self {
        Self {
            quotes,
            file_storage,
            uploads,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AttachQuoteFileRequest,
    ) -> Result<AttachQuoteFileResponse, UseCaseError> {
        let (uploaded_by, purchase_request) =
            sender(&self.quotes, actor, request.request_id, request.quote_id).await?;
        let quote_id = request.quote_id;
        // A task of its own: a request dropped midway still ends in a file attached and its upload
        // settled, or in nothing stored and its upload given back.
        let (usecase, owner) = (self.clone(), actor.clone());
        let attaching = async move { usecase.claim_and_attach(&owner, request, uploaded_by).await };
        let (file, already_attached) = tokio::spawn(attaching.in_current_span())
            .await
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))??;
        Ok(AttachQuoteFileResponse {
            files: self
                .quotes
                .respond(actor, &purchase_request, quote_id, vec![file])
                .await?,
            already_attached,
        })
    }

    async fn claim_and_attach(
        &self,
        actor: &Actor,
        request: AttachQuoteFileRequest,
        uploaded_by: Uuid,
    ) -> Result<(QuoteFile, bool), UseCaseError> {
        let staged = self
            .uploads
            .claim(
                actor,
                request.upload_id,
                QUOTE_FILE,
                &quote_file_key(request.request_id, request.quote_id),
            )
            .await?;
        let claim = staged.claim;
        let quote_id = request.quote_id;
        let attached = self.attach(actor, request, uploaded_by, staged).await;
        let ended = if attached.is_ok() {
            self.uploads.settle(&claim).await
        } else {
            self.uploads.release(&claim).await
        };
        if ended.is_err() {
            tracing::warn!(%quote_id, "the upload of a quote's file was left claimed");
        }
        attached
    }

    async fn attach(
        &self,
        actor: &Actor,
        request: AttachQuoteFileRequest,
        uploaded_by: Uuid,
        mut staged: StagedFile,
    ) -> Result<(QuoteFile, bool), UseCaseError> {
        let (media, bytes) = read_record_file(QUOTE_FILE, &mut staged).await?;
        let file = QuoteFile::new(NewQuoteFile {
            company_id: actor.company_id(),
            quote_id: request.quote_id,
            media,
            size_bytes: bytes.len(),
            sha256: hex::encode(Sha256::digest(&bytes)),
            original_name: request.original_name,
            uploaded_by,
        })?;
        let kept = self
            .quotes
            .files
            .of_quote(file.company_id, file.quote_id)
            .await?;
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
        self.save(actor, request.request_id, file).await
    }

    async fn store(&self, file: &QuoteFile, bytes: Bytes) -> Result<(), UseCaseError> {
        if let Some(key) = file.preview_key() {
            let preview = preview(bytes.clone()).await?;
            self.file_storage
                .put(&key, single(Bytes::from(preview)))
                .await?;
        }
        self.file_storage.put(&file.key(), single(bytes)).await
    }

    async fn save(
        &self,
        actor: &Actor,
        request_id: Uuid,
        file: QuoteFile,
    ) -> Result<(QuoteFile, bool), UseCaseError> {
        let action =
            ActionPerformed::new(actor, "procurement.quote_file.send", "quote_file", file.id)
                .after(file_state(&file))
                .personal_fields(PERSONAL_FIELDS)
                .read_permission(PRICES);
        let refusal: UseCaseError = match self.quotes.files.add(request_id, &file, action).await {
            Ok(Added::Saved) => return Ok((file, false)),
            Ok(Added::Same(same)) => {
                delete_objects(&*self.file_storage, &file).await;
                return Ok((same, true));
            }
            Ok(Added::Full) => limit_reached().into(),
            Err(error) => match self.quotes.files.is_saved(request_id, &file).await {
                Ok(true) => return Ok((file, false)),
                Ok(false) => error.into(),
                Err(_) => {
                    tracing::warn!(
                        quote_file_id = %file.id,
                        "could not tell whether a quote's file was saved; its objects are kept"
                    );
                    return Err(error.into());
                }
            },
        };
        delete_objects(&*self.file_storage, &file).await;
        Err(refusal)
    }
}
