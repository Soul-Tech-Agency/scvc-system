//! `upload_id` and `file_name` in place of the `file` part (ADR 0029 D5): a target route claims
//! the staged file, reads it as the request's own body, then settles it or gives it back.
use std::sync::Arc;

use axum::extract::multipart::Field;
use axum::{Extension, Router};
use bytes::Bytes;
use futures_util::StreamExt;
use shared_kernel::storage::{
    OriginalName, StagedClaim, StagedUploads, UploadPurpose, UploadTargetKey,
};
use shared_kernel::{Actor, UseCaseError};
use tokio::sync::mpsc;
use uuid::Uuid;

use super::contract_attachment::{PART_TIMEOUT, Upload, ended};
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

pub(super) fn uploads_of(staging: &Staging) -> Option<&dyn StagedUploads> {
    staging
        .as_ref()
        .map(|Extension(StagedUploadsHandle(uploads))| &**uploads)
}

/// Both `file` and `upload_id`, or neither.
pub(super) fn one_file() -> UseCaseError {
    invalid("file", "Envie exatamente um arquivo.")
}

/// After the route's answer is known: a saved file ends its upload, any other gives it back. A
/// failure here never changes the answer; the lease runs out by itself.
pub(super) async fn finish(uploads: &dyn StagedUploads, claim: &StagedClaim, saved: bool) {
    let (step, result) = if saved {
        ("settle", uploads.settle(claim).await)
    } else {
        ("release", uploads.release(claim).await)
    };
    if result.is_err() {
        tracing::warn!(step, "could not end the claim of a staged upload");
    }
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
    while let Some(chunk) = field.chunk().await.map_err(|error| ended(&error))? {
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
    pub uploads: Option<&'a dyn StagedUploads>,
    pub actor: &'a Actor,
    pub purpose: UploadPurpose,
    pub target: UploadTargetKey,
}

impl StagedSource<'_> {
    /// Claims the file and hands its bytes to the use case, as the request's body would be. A
    /// refused claim reaches the use case as the body's first item, before anything is stored.
    pub(super) async fn forward(
        &self,
        uploads: &dyn StagedUploads,
        fields: &StagedFields,
        sender: &mpsc::Sender<Result<Bytes, UseCaseError>>,
        original_name: &FileNameCell,
    ) -> Result<Option<StagedClaim>, Upload> {
        let Some(upload_id) = &fields.upload_id else {
            let _ = sender.send(Err(one_file())).await;
            return Ok(None);
        };
        let (id, name) =
            staged_file(upload_id, fields.file_name.as_deref()).ok_or(Upload::Malformed)?;
        *original_name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = name;
        let mut file = match uploads
            .claim(self.actor, id, self.purpose, &self.target)
            .await
        {
            Ok(file) => file,
            Err(error) => {
                let _ = sender.send(Err(error)).await;
                return Ok(None);
            }
        };
        while let Some(chunk) = file.body.next().await {
            if sender.send(chunk).await.is_err() {
                break;
            }
        }
        Ok(Some(file.claim))
    }

    pub(super) async fn finish(&self, claim: Option<StagedClaim>, saved: bool) {
        if let (Some(uploads), Some(claim)) = (self.uploads, claim) {
            finish(uploads, &claim, saved).await;
        }
    }
}
