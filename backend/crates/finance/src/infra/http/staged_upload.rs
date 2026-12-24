//! `upload_id` and `file_name` in place of the `file` part (ADR 0029 D5): a target route claims
//! the staged file, reads it as the request's own body, then settles it or gives it back.
use std::sync::Arc;

use async_trait::async_trait;
use axum::extract::multipart::Field;
use axum::{Extension, Router};
use bytes::Bytes;
use futures_util::StreamExt;
use shared_kernel::storage::{
    ByteStream, FileStorage, OriginalName, StagedClaim, StagedUploads, StoredFile, UploadPurpose,
    UploadTargetKey,
};
use shared_kernel::{Actor, DetailedStatus, RepositoryError, UseCaseError};
use tokio::sync::{mpsc, watch};
use tracing::Instrument;
use uuid::Uuid;

use super::contract_attachment::{self, PART_TIMEOUT, Upload};
use crate::application::usecases::contract_attachment::send::FileNameCell;
use crate::application::usecases::invalid;

pub(super) const UPLOAD_ID_PART: &str = "upload_id";
pub(super) const FILE_NAME_PART: &str = "file_name";
const FIELD_LIMIT: usize = 16 * 1024;

#[derive(Clone)]
pub struct StagedUploadsHandle(Arc<dyn StagedUploads>);

/// `None` until `app` calls `with_staged_uploads`: `upload_id` is then an unknown part.
pub(super) type Staging = Option<Extension<StagedUploadsHandle>>;

/// Lets the upload routes of a finance router take a file sent in parts.
pub fn with_staged_uploads(router: Router, uploads: Arc<dyn StagedUploads>) -> Router {
    router.layer(Extension(StagedUploadsHandle(uploads)))
}

/// What one request does with files sent in parts.
pub(super) struct RequestUploads {
    uploads: Option<Arc<dyn StagedUploads>>,
    /// Watched by every storage handle of the request: with none left, nothing of the request can
    /// store or delete an object any more.
    objects: Arc<watch::Sender<()>>,
}

impl RequestUploads {
    pub(super) fn new(staging: Staging) -> Self {
        Self {
            uploads: staging.map(|Extension(StagedUploadsHandle(uploads))| uploads),
            objects: Arc::new(watch::Sender::new(())),
        }
    }

    pub(super) fn taken(&self) -> bool {
        self.uploads.is_some()
    }

    /// The storage for the request's use case. A claim dropped midway is given back only after
    /// the last clone of it is gone, the one of a stored file still being settled included.
    pub(super) fn storage(&self, inner: Arc<dyn FileStorage>) -> Arc<dyn FileStorage> {
        Arc::new(RequestStorage {
            inner,
            _in_use: self.objects.subscribe(),
        })
    }

    /// Claims in a task of its own, so a request dropped meanwhile still gives the file back.
    pub(super) async fn claim(
        &self,
        actor: &Actor,
        id: Uuid,
        purpose: UploadPurpose,
        target: UploadTargetKey,
    ) -> Result<(RequestClaim, ByteStream), UseCaseError> {
        let uploads = self.uploads.clone().ok_or_else(one_file)?;
        let objects = self.objects.clone();
        let actor = actor.clone();
        let claiming = async move {
            let file = uploads.claim(&actor, id, purpose, &target).await?;
            let claim = RequestClaim {
                uploads,
                objects,
                claim: Some(file.claim),
            };
            Ok((claim, file.body))
        };
        tokio::spawn(claiming.in_current_span())
            .await
            .map_err(|error| RepositoryError::Unexpected(error.into()))?
    }
}

struct RequestStorage {
    inner: Arc<dyn FileStorage>,
    _in_use: watch::Receiver<()>,
}

#[async_trait]
impl FileStorage for RequestStorage {
    async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError> {
        self.inner.put(key, body).await
    }

    async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError> {
        self.inner.get(key).await
    }

    async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
        self.inner.delete(key).await
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
        self.inner.delete_prefix(prefix).await
    }
}

/// A claim held by one request. Dropped before `finish` ends (the client gone, the timeout), it
/// gives the file back after what the request stored was settled, so the retry doesn't wait for
/// the lease; one whose record was saved finds that record again.
pub(super) struct RequestClaim {
    uploads: Arc<dyn StagedUploads>,
    objects: Arc<watch::Sender<()>>,
    claim: Option<StagedClaim>,
}

impl RequestClaim {
    /// After the route's answer is known: a saved file ends its upload, any other gives it back.
    /// A failure here never changes the answer; the lease runs out by itself.
    pub(super) async fn finish(mut self, saved: bool) {
        let Some(claim) = self.claim else {
            return;
        };
        if saved {
            ended("settle", self.uploads.settle(&claim).await);
        } else {
            ended("release", self.uploads.release(&claim).await);
        }
        self.claim = None;
    }
}

impl Drop for RequestClaim {
    fn drop(&mut self) {
        let Some(claim) = self.claim.take() else {
            return;
        };
        let uploads = self.uploads.clone();
        let objects = self.objects.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                objects.closed().await;
                ended("release", uploads.release(&claim).await);
            });
        }
    }
}

fn ended(step: &'static str, result: Result<(), UseCaseError>) {
    if result.is_err() {
        tracing::warn!(step, "could not end the claim of a staged upload");
    }
}

/// The upload is over (410): with an `Idempotency-Key` already used, the retry of a saved request.
pub(super) fn is_over(error: &UseCaseError) -> bool {
    matches!(error, UseCaseError::Detailed(detailed) if detailed.status == DetailedStatus::Gone)
}

/// Both `file` and `upload_id`, or neither.
pub(super) fn one_file() -> UseCaseError {
    invalid("file", "Envie exatamente um arquivo.")
}

/// The text parts sent in place of `file` on an attachment route.
#[derive(Default)]
pub(super) struct StagedFields {
    pub upload_id: Option<String>,
    file_name: Option<String>,
}

impl StagedFields {
    pub(super) fn is_empty(&self) -> bool {
        self.upload_id.is_none() && self.file_name.is_none()
    }

    pub(super) async fn read(&mut self, mut field: Field<'_>) -> Result<(), Upload> {
        let slot = match field.name() {
            Some(UPLOAD_ID_PART) => &mut self.upload_id,
            Some(FILE_NAME_PART) => &mut self.file_name,
            _ => return Err(Upload::Malformed),
        };
        if slot.is_some() {
            return Err(Upload::Malformed);
        }
        *slot = Some(
            tokio::time::timeout(PART_TIMEOUT, text(&mut field))
                .await
                .unwrap_or(Err(Upload::TooSlow))?,
        );
        Ok(())
    }
}

async fn text(field: &mut Field<'_>) -> Result<String, Upload> {
    let mut bytes = Vec::new();
    while let Some(chunk) = field
        .chunk()
        .await
        .map_err(|error| contract_attachment::ended(&error))?
    {
        if bytes.len() + chunk.len() > FIELD_LIMIT {
            return Err(Upload::Malformed);
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| Upload::Malformed)
}

/// The upload id and the file's name, both required; the id must be a UUID.
pub(super) fn staged_file(
    upload_id: &str,
    file_name: Option<&str>,
) -> Option<(Uuid, Option<OriginalName>)> {
    Some((
        upload_id.trim().parse().ok()?,
        OriginalName::new(file_name?),
    ))
}

/// Where an attachment route's staged file comes from, and the record it must be bound to.
pub(super) struct StagedSource<'a> {
    pub uploads: &'a RequestUploads,
    pub actor: &'a Actor,
    pub purpose: UploadPurpose,
    pub target: UploadTargetKey,
}

impl StagedSource<'_> {
    /// Claims the file and hands its bytes to the use case, as the request's body would be. A
    /// refused claim reaches the use case as the body's first item, before anything is stored.
    pub(super) async fn forward(
        &self,
        fields: &StagedFields,
        sender: &mpsc::Sender<Result<Bytes, UseCaseError>>,
        original_name: &FileNameCell,
    ) -> Result<Option<RequestClaim>, Upload> {
        let Some(upload_id) = &fields.upload_id else {
            let _ = sender.send(Err(one_file())).await;
            return Ok(None);
        };
        let (id, name) =
            staged_file(upload_id, fields.file_name.as_deref()).ok_or(Upload::Malformed)?;
        *original_name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = name;
        let claimed = self
            .uploads
            .claim(self.actor, id, self.purpose, self.target)
            .await;
        let (claim, mut body) = match claimed {
            Ok(claimed) => claimed,
            Err(error) => {
                let _ = sender.send(Err(error)).await;
                return Ok(None);
            }
        };
        while let Some(chunk) = body.next().await {
            if sender.send(chunk).await.is_err() {
                break;
            }
        }
        Ok(Some(claim))
    }
}
