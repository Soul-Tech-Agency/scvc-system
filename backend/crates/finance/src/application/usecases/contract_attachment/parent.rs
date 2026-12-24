use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{ByteStream, FileStorage};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::Meter;
use super::send::{FileNameCell, SavedProbe, Unsaved, sniff, store_upload};
use crate::enterprise::entities::contract_attachment::{
    ContractAttachment, ContractAttachmentUpload, LIMIT, limit_reached,
};

/// What saving an attachment under its parent's lock answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParentAttachmentAdded<A> {
    Added,
    Existing(A),
    LimitReached,
    ParentGone,
}

/// A record that holds signed copies (a contract, a partner contract): the one `send` pipeline
/// runs over it (ADR 0019 Note 4, ADR 0034 D4).
#[async_trait]
pub trait AttachmentParent: Send + Sync {
    type Attachment: Clone + Send + Sync;

    fn id(&self) -> Uuid;

    fn not_found(&self) -> UseCaseError;

    fn probe(&self) -> Arc<dyn SavedProbe>;

    fn is_removed(attachment: &Self::Attachment) -> bool;

    fn attachment(&self, file: ContractAttachment) -> Self::Attachment;

    async fn attachments(&self, company_id: Uuid)
    -> Result<Vec<Self::Attachment>, RepositoryError>;

    fn created(
        &self,
        actor: &Actor,
        all: &[Self::Attachment],
        attachment: &Self::Attachment,
    ) -> ActionPerformed;

    async fn add(
        &self,
        attachment: &Self::Attachment,
        action: ActionPerformed,
    ) -> Result<ParentAttachmentAdded<Self::Attachment>, RepositoryError>;
}

/// Before the body is read: room for another file among the parent's attachments not removed.
pub async fn ensure_room<P: AttachmentParent>(
    parent: &P,
    company_id: Uuid,
) -> Result<(), UseCaseError> {
    let kept = parent
        .attachments(company_id)
        .await?
        .iter()
        .filter(|attachment| !P::is_removed(attachment))
        .count();
    if kept >= LIMIT {
        return Err(limit_reached().into());
    }
    Ok(())
}

pub struct SendAttachmentRequest<'a, P> {
    pub parent: &'a P,
    pub uploaded_by: Uuid,
    pub body: ByteStream,
    pub original_name: Option<FileNameCell>,
}

pub struct SendAttachmentResponse<A> {
    pub data: A,
    pub created: bool,
}

pub struct SendAttachmentUseCase {
    file_storage: Arc<dyn FileStorage>,
}

impl SendAttachmentUseCase {
    pub fn new(file_storage: Arc<dyn FileStorage>) -> Self {
        Self { file_storage }
    }

    pub async fn handle<P: AttachmentParent>(
        &self,
        actor: &Actor,
        request: SendAttachmentRequest<'_, P>,
    ) -> Result<SendAttachmentResponse<P::Attachment>, UseCaseError> {
        let SendAttachmentRequest {
            parent,
            uploaded_by,
            body,
            original_name,
        } = request;
        let (media, body) = sniff(body).await?;
        let upload =
            ContractAttachmentUpload::new(actor.company_id(), parent.id(), media, uploaded_by)?;
        let unsaved = Unsaved::new(
            self.file_storage.clone(),
            parent.probe(),
            parent.id(),
            &upload,
        );
        let meter = Meter::new(media);
        if let Err(error) = store_upload(&*self.file_storage, &upload, &meter, body).await {
            unsaved.discard().await;
            return Err(error);
        }
        let (size_bytes, sha256) = meter.finish();
        let attachment = match upload.stored(size_bytes, sha256) {
            Ok(file) => parent.attachment(file.named(original_name.and_then(|cell| {
                cell.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone()
            }))),
            Err(error) => {
                unsaved.discard().await;
                return Err(error.into());
            }
        };
        let mut all = match parent.attachments(actor.company_id()).await {
            Ok(all) => all,
            Err(error) => {
                unsaved.discard().await;
                return Err(error.into());
            }
        };
        all.push(attachment.clone());
        let action = parent.created(actor, &all, &attachment);
        match parent.add(&attachment, action).await {
            Ok(ParentAttachmentAdded::Added) => {
                unsaved.saved();
                Ok(SendAttachmentResponse {
                    data: attachment,
                    created: true,
                })
            }
            Ok(ParentAttachmentAdded::Existing(existing)) => {
                unsaved.discard().await;
                Ok(SendAttachmentResponse {
                    data: existing,
                    created: false,
                })
            }
            Ok(ParentAttachmentAdded::LimitReached) => {
                unsaved.discard().await;
                Err(limit_reached().into())
            }
            Ok(ParentAttachmentAdded::ParentGone) => {
                unsaved.discard().await;
                Err(parent.not_found())
            }
            Err(error) => {
                unsaved.discard_unless_saved().await;
                Err(error.into())
            }
        }
    }
}
