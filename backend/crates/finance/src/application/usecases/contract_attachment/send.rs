use std::sync::Arc;

use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{ByteStream, FileStorage, MediaType};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::get_file::{AttachmentView, attachment_view};
use super::preview::preview;
use super::{Meter, attachment_state, system_name};
use crate::application::repositories::traits::contract_attachment_repository::{
    AttachmentAdded, ContractAttachmentRepository,
};
use crate::application::usecases::{Ports, Repositories};
use crate::documents::s0a_stub::OriginalName;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_attachment::{
    ContractAttachmentUpload, LIMIT, POLICY, limit_reached,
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

fn single(bytes: Bytes) -> ByteStream {
    futures_util::stream::once(async move { Ok(bytes) }).boxed()
}

struct Unsaved {
    file_storage: Arc<dyn FileStorage>,
    attachments: Arc<dyn ContractAttachmentRepository>,
    company_id: Uuid,
    contract_id: Uuid,
    attachment_id: Uuid,
    keys: Vec<String>,
    saved: bool,
}

impl Unsaved {
    fn new(
        file_storage: Arc<dyn FileStorage>,
        attachments: Arc<dyn ContractAttachmentRepository>,
        contract: &Contract,
        upload: &ContractAttachmentUpload,
    ) -> Self {
        Self {
            file_storage,
            attachments,
            company_id: contract.company_id(),
            contract_id: contract.id(),
            attachment_id: upload.id(),
            keys: std::iter::once(upload.key())
                .chain(upload.preview_key())
                .collect(),
            saved: false,
        }
    }

    fn saved(mut self) {
        self.saved = true;
    }

    async fn discard(mut self) {
        self.saved = true;
        delete_all(&*self.file_storage, self.attachment_id, &self.keys).await;
    }
}

impl Drop for Unsaved {
    fn drop(&mut self) {
        if self.saved {
            return;
        }
        let file_storage = self.file_storage.clone();
        let attachments = self.attachments.clone();
        let (company_id, contract_id, attachment_id) =
            (self.company_id, self.contract_id, self.attachment_id);
        let keys = std::mem::take(&mut self.keys);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                match attachments
                    .is_saved(company_id, contract_id, attachment_id)
                    .await
                {
                    Ok(false) => delete_all(&*file_storage, attachment_id, &keys).await,
                    Ok(true) => {}
                    Err(_) => tracing::warn!(
                        %attachment_id,
                        "could not tell whether a dropped contract attachment was saved; its objects are kept"
                    ),
                }
            });
        }
    }
}

async fn delete_all(file_storage: &dyn FileStorage, attachment_id: Uuid, keys: &[String]) {
    for key in keys {
        if file_storage.delete(key).await.is_err() {
            tracing::warn!(%attachment_id, "could not delete a discarded contract attachment's object");
        }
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

    async fn kept(&self, company_id: Uuid, contract_id: Uuid) -> Result<usize, UseCaseError> {
        Ok(self
            .repositories
            .contract_attachments
            .of_contracts(company_id, &[contract_id])
            .await?
            .iter()
            .filter(|attachment| !attachment.is_removed())
            .count())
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
        if self.kept(actor.company_id(), contract.id()).await? >= LIMIT {
            return Err(limit_reached().into());
        }
        Ok(SendPermit {
            contract,
            uploaded_by,
        })
    }

    async fn store(
        &self,
        upload: &ContractAttachmentUpload,
        meter: &Meter,
        body: ByteStream,
    ) -> Result<(), UseCaseError> {
        let body = meter.wrap(body);
        let Some(preview_key) = upload.preview_key() else {
            return match self.file_storage.put(&upload.key(), body).await {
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
        self.file_storage.put(&upload.key(), single(photo)).await?;
        self.file_storage
            .put(&preview_key, single(Bytes::from(preview)))
            .await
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
        let mut body = request.body.fuse();
        let mut head = BytesMut::new();
        while head.len() < SNIFF_BYTES {
            match body.next().await {
                Some(chunk) => head.extend_from_slice(&chunk?),
                None => break,
            }
        }
        let media = MediaType::sniff_for(&head, &POLICY)?;
        let upload =
            ContractAttachmentUpload::new(actor.company_id(), contract.id(), media, uploaded_by)?;

        let unsaved = Unsaved::new(
            self.file_storage.clone(),
            self.repositories.contract_attachments.clone(),
            &contract,
            &upload,
        );
        let meter = Meter::new(media);
        let body = single(head.freeze()).chain(body).boxed();
        if let Err(error) = self.store(&upload, &meter, body).await {
            unsaved.discard().await;
            return Err(error);
        }
        let (size_bytes, sha256) = meter.finish();
        let original_name = request
            .original_name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let attachment = match upload.stored(size_bytes, sha256) {
            Ok(attachment) => attachment.named(original_name),
            Err(error) => {
                unsaved.discard().await;
                return Err(error.into());
            }
        };
        let mut all = match self
            .repositories
            .contract_attachments
            .of_contracts(actor.company_id(), &[contract.id()])
            .await
        {
            Ok(all) => all,
            Err(error) => {
                unsaved.discard().await;
                return Err(error.into());
            }
        };
        all.push(attachment.clone());
        let file_name = system_name(&contract, &all, &attachment);
        let action = ActionPerformed::new(
            actor,
            "finance.contract_attachment.create",
            "contract_attachment",
            attachment.id(),
        )
        .after(attachment_state(&attachment, &file_name))
        .personal_fields(["/original_name"])
        .subject_ids([contract.partner_id()]);
        let (saved, created) = match self
            .repositories
            .contract_attachments
            .add(&attachment, action)
            .await
        {
            Ok(AttachmentAdded::Added) => {
                unsaved.saved();
                (attachment, true)
            }
            Ok(AttachmentAdded::Existing(existing)) => {
                unsaved.discard().await;
                (existing, false)
            }
            Ok(AttachmentAdded::LimitReached) => {
                unsaved.discard().await;
                return Err(limit_reached().into());
            }
            Ok(AttachmentAdded::ContractGone) => {
                unsaved.discard().await;
                return Err(UseCaseError::NotFound("contract"));
            }
            Err(error) => {
                unsaved.discard().await;
                return Err(error.into());
            }
        };

        let data = attachment_view(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            &contract,
            saved,
        )
        .await?;
        Ok(SendContractAttachmentResponse { data, created })
    }
}
