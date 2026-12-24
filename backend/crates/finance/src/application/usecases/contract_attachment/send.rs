use std::sync::Arc;

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{ByteStream, FileStorage, MediaType, OriginalName};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::get_file::{AttachmentView, attachment_view};
use super::parent::{
    AttachmentParent, ParentAttachmentAdded, SendAttachmentRequest, SendAttachmentUseCase,
    ensure_room,
};
use super::preview::preview;
use super::{Meter, attachment_state, system_name};
use crate::application::repositories::traits::contract_attachment_repository::{
    AttachmentAdded, ContractAttachmentRepository,
};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_attachment::{
    ContractAttachment, ContractAttachmentUpload, POLICY,
};

const SNIFF_BYTES: usize = 64;

pub struct SendPermit {
    contract: Contract,
    uploaded_by: Uuid,
}

/// The file part's name, known once the part starts (ADR 0016 Decision 14).
pub type FileNameCell = Arc<std::sync::Mutex<Option<OriginalName>>>;

pub struct SendContractAttachmentRequest {
    pub permit: SendPermit,
    pub body: ByteStream,
    pub original_name: FileNameCell,
}

pub struct SendContractAttachmentResponse {
    pub data: AttachmentView,
    pub created: bool,
}

pub struct SendContractAttachmentUseCase {
    repositories: Repositories,
    ports: Ports,
    file_storage: Arc<dyn FileStorage>,
}

pub(crate) fn single(bytes: Bytes) -> ByteStream {
    futures_util::stream::once(async move { Ok(bytes) }).boxed()
}

/// Whether an attachment of a parent (a contract, a partner contract) reached the database: what
/// the stored-but-unsaved objects of a dropped request wait for.
#[async_trait]
pub trait SavedProbe: Send + Sync {
    async fn is_saved(
        &self,
        company_id: Uuid,
        parent_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError>;
}

struct ContractProbe(Arc<dyn ContractAttachmentRepository>);

#[async_trait]
impl SavedProbe for ContractProbe {
    async fn is_saved(
        &self,
        company_id: Uuid,
        parent_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        self.0.is_saved(company_id, parent_id, id).await
    }
}

pub(crate) struct Unsaved {
    file_storage: Arc<dyn FileStorage>,
    probe: Arc<dyn SavedProbe>,
    company_id: Uuid,
    contract_id: Uuid,
    attachment_id: Uuid,
    keys: Vec<String>,
    saved: bool,
}

impl Unsaved {
    pub(crate) fn new(
        file_storage: Arc<dyn FileStorage>,
        probe: Arc<dyn SavedProbe>,
        parent_id: Uuid,
        upload: &ContractAttachmentUpload,
    ) -> Self {
        Self {
            file_storage,
            probe,
            company_id: upload.company_id(),
            contract_id: parent_id,
            attachment_id: upload.id(),
            keys: std::iter::once(upload.key())
                .chain(upload.preview_key())
                .collect(),
            saved: false,
        }
    }

    pub(crate) fn saved(mut self) {
        self.saved = true;
    }

    pub(crate) async fn discard(mut self) {
        self.saved = true;
        delete_all(&*self.file_storage, self.attachment_id, &self.keys).await;
    }

    /// After a save that answered an error, which may still have reached the database: deletes
    /// the objects only when the repository answers that the attachment was not saved.
    pub(crate) async fn discard_unless_saved(mut self) {
        delete_unless_saved(
            &*self.file_storage,
            &*self.probe,
            (self.company_id, self.contract_id, self.attachment_id),
            &self.keys,
        )
        .await;
        self.saved = true;
    }
}

impl Drop for Unsaved {
    fn drop(&mut self) {
        if self.saved {
            return;
        }
        let file_storage = self.file_storage.clone();
        let probe = self.probe.clone();
        let ids = (self.company_id, self.contract_id, self.attachment_id);
        let keys = std::mem::take(&mut self.keys);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                delete_unless_saved(&*file_storage, &*probe, ids, &keys).await;
            });
        }
    }
}

async fn delete_unless_saved(
    file_storage: &dyn FileStorage,
    probe: &dyn SavedProbe,
    (company_id, parent_id, attachment_id): (Uuid, Uuid, Uuid),
    keys: &[String],
) {
    match probe.is_saved(company_id, parent_id, attachment_id).await {
        Ok(false) => delete_all(file_storage, attachment_id, keys).await,
        Ok(true) => {}
        Err(_) => tracing::warn!(
            %attachment_id,
            "could not tell whether a contract attachment was saved; its objects are kept"
        ),
    }
}

async fn delete_all(file_storage: &dyn FileStorage, attachment_id: Uuid, keys: &[String]) {
    for key in keys {
        if file_storage.delete(key).await.is_err() {
            tracing::warn!(%attachment_id, "could not delete a discarded contract attachment's object");
        }
    }
}

/// Stores the file (and a photo's preview) while the meter counts and hashes it.
pub(crate) async fn store_upload(
    file_storage: &dyn FileStorage,
    upload: &ContractAttachmentUpload,
    meter: &Meter,
    body: ByteStream,
) -> Result<(), UseCaseError> {
    let body = meter.wrap(body);
    let Some(preview_key) = upload.preview_key() else {
        return match file_storage.put(&upload.key(), body).await {
            Ok(()) => Ok(()),
            Err(error) => Err(meter.over_limit().unwrap_or(error)),
        };
    };
    let photo: Vec<Bytes> = body
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .collect::<Result<_, _>>()?;
    let photo = Bytes::from(photo.concat());
    let preview = preview(photo.clone()).await?;
    file_storage.put(&upload.key(), single(photo)).await?;
    file_storage
        .put(&preview_key, single(Bytes::from(preview)))
        .await
}

/// Reads the first bytes to tell the kind and puts them back in front of the rest of the body.
pub(crate) async fn sniff(body: ByteStream) -> Result<(MediaType, ByteStream), UseCaseError> {
    let mut body = body.fuse();
    let mut head = BytesMut::new();
    while head.len() < SNIFF_BYTES {
        match body.next().await {
            Some(chunk) => head.extend_from_slice(&chunk?),
            None => break,
        }
    }
    let media = MediaType::sniff_for(&head, &POLICY)?;
    Ok((media, single(head.freeze()).chain(body).boxed()))
}

struct ContractParent<'a> {
    contract: &'a Contract,
    attachments: &'a Arc<dyn ContractAttachmentRepository>,
}

#[async_trait]
impl AttachmentParent for ContractParent<'_> {
    type Attachment = ContractAttachment;

    fn id(&self) -> Uuid {
        self.contract.id()
    }

    fn not_found(&self) -> UseCaseError {
        UseCaseError::NotFound("contract")
    }

    fn probe(&self) -> Arc<dyn SavedProbe> {
        Arc::new(ContractProbe(self.attachments.clone()))
    }

    fn is_removed(attachment: &ContractAttachment) -> bool {
        attachment.is_removed()
    }

    fn attachment(&self, file: ContractAttachment) -> ContractAttachment {
        file
    }

    async fn attachments(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<ContractAttachment>, RepositoryError> {
        self.attachments
            .of_contracts(company_id, &[self.contract.id()])
            .await
    }

    fn created(
        &self,
        actor: &Actor,
        all: &[ContractAttachment],
        attachment: &ContractAttachment,
    ) -> ActionPerformed {
        let file_name = system_name(self.contract, all, attachment);
        ActionPerformed::new(
            actor,
            "finance.contract_attachment.create",
            "contract_attachment",
            attachment.id(),
        )
        .after(attachment_state(attachment, &file_name))
        .personal_fields(["/original_name"])
        .subject_ids([self.contract.partner_id()])
    }

    async fn add(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
    ) -> Result<ParentAttachmentAdded<ContractAttachment>, RepositoryError> {
        Ok(match self.attachments.add(attachment, action).await? {
            AttachmentAdded::Added => ParentAttachmentAdded::Added,
            AttachmentAdded::Existing(existing) => ParentAttachmentAdded::Existing(existing),
            AttachmentAdded::LimitReached => ParentAttachmentAdded::LimitReached,
            AttachmentAdded::ContractGone => ParentAttachmentAdded::ParentGone,
        })
    }
}

impl SendContractAttachmentUseCase {
    pub fn new(
        repositories: Repositories,
        ports: Ports,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            repositories,
            ports,
            file_storage,
        }
    }

    fn parent<'a>(&'a self, contract: &'a Contract) -> ContractParent<'a> {
        ContractParent {
            contract,
            attachments: &self.repositories.contract_attachments,
        }
    }

    pub async fn authorize(
        &self,
        actor: &Actor,
        contract_id: Uuid,
    ) -> Result<SendPermit, UseCaseError> {
        let uploaded_by = actor.caller().require_user()?;
        actor.require("contract:update")?;
        let contract = self
            .repositories
            .contracts
            .find(actor.company_id(), contract_id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        ensure_room(&self.parent(&contract), actor.company_id()).await?;
        Ok(SendPermit {
            contract,
            uploaded_by,
        })
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SendContractAttachmentRequest,
    ) -> Result<SendContractAttachmentResponse, UseCaseError> {
        let SendPermit {
            contract,
            uploaded_by,
        } = request.permit;
        let sent = SendAttachmentUseCase::new(self.file_storage.clone())
            .handle(
                actor,
                SendAttachmentRequest {
                    parent: &self.parent(&contract),
                    uploaded_by,
                    body: request.body,
                    original_name: Some(request.original_name),
                },
            )
            .await?;
        let data = attachment_view(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            &contract,
            sent.data,
        )
        .await?;
        Ok(SendContractAttachmentResponse {
            data,
            created: sent.created,
        })
    }
}
