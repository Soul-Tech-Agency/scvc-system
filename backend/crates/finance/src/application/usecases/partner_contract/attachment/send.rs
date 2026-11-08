use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{PartnerAttachmentView, action, attachment_state, system_name, view_of};
use crate::application::repositories::traits::partner_contract_attachment_repository::{
    PartnerAttachmentAdded, PartnerContractAttachmentRepository,
};
use crate::application::usecases::contract_attachment::Meter;
use crate::application::usecases::contract_attachment::send::{
    SavedProbe, Unsaved, sniff, store_upload,
};
use crate::application::usecases::partner_contract::{UPDATE, find_contract, require_member};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::contract_attachment::{
    ContractAttachmentUpload, LIMIT, limit_reached,
};
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;
use shared_kernel::storage::ByteStream;

pub struct SendPartnerAttachmentPermit {
    contract: PartnerContract,
    uploaded_by: Uuid,
}

pub struct SendPartnerAttachmentRequest {
    pub permit: SendPartnerAttachmentPermit,
    pub body: ByteStream,
}

pub struct SendPartnerAttachmentResponse {
    pub data: PartnerAttachmentView,
    pub created: bool,
}

struct PartnerProbe(Arc<dyn PartnerContractAttachmentRepository>);

#[async_trait]
impl SavedProbe for PartnerProbe {
    async fn is_saved(
        &self,
        company_id: Uuid,
        parent_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        self.0.is_saved(company_id, parent_id, id).await
    }
}

pub struct SendPartnerAttachmentUseCase {
    repositories: Repositories,
    ports: Ports,
    file_storage: Arc<dyn FileStorage>,
}

impl SendPartnerAttachmentUseCase {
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

    /// Before the body is read: a member with `partner_contract:update`, a contract of the
    /// company not removed, and room for another file (a closed contract takes files too).
    pub async fn authorize(
        &self,
        actor: &Actor,
        contract_id: Uuid,
    ) -> Result<SendPartnerAttachmentPermit, UseCaseError> {
        require_member(actor, UPDATE)?;
        let uploaded_by = actor.caller().require_user()?;
        let contract = find_contract(&self.repositories, actor.company_id(), contract_id).await?;
        let kept = self
            .repositories
            .partner_contract_attachments
            .of_contracts(actor.company_id(), &[contract.id()])
            .await?
            .iter()
            .filter(|attachment| !attachment.is_removed())
            .count();
        if kept >= LIMIT {
            return Err(limit_reached().into());
        }
        Ok(SendPartnerAttachmentPermit {
            contract,
            uploaded_by,
        })
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SendPartnerAttachmentRequest,
    ) -> Result<SendPartnerAttachmentResponse, UseCaseError> {
        let SendPartnerAttachmentPermit {
            contract,
            uploaded_by,
        } = request.permit;
        let (media, body) = sniff(request.body).await?;
        let upload =
            ContractAttachmentUpload::new(actor.company_id(), contract.id(), media, uploaded_by)?;
        let unsaved = Unsaved::new(
            self.file_storage.clone(),
            Arc::new(PartnerProbe(
                self.repositories.partner_contract_attachments.clone(),
            )),
            contract.id(),
            &upload,
        );
        let meter = Meter::new(media);
        if let Err(error) = store_upload(&*self.file_storage, &upload, &meter, body).await {
            unsaved.discard().await;
            return Err(error);
        }
        let (size_bytes, sha256) = meter.finish();
        let file = match upload.stored(size_bytes, sha256) {
            Ok(file) => file,
            Err(error) => {
                unsaved.discard().await;
                return Err(error.into());
            }
        };
        let attachment = PartnerContractAttachment::new(file, None);
        let mut all = match self
            .repositories
            .partner_contract_attachments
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
        let performed = action(
            actor,
            "finance.partner_contract_attachment.create",
            &contract,
            None,
            attachment_state(&attachment, &file_name),
            attachment.id(),
        );
        let (saved, created) = match self
            .repositories
            .partner_contract_attachments
            .add(&attachment, performed)
            .await
        {
            Ok(PartnerAttachmentAdded::Added) => {
                unsaved.saved();
                (attachment, true)
            }
            Ok(PartnerAttachmentAdded::Existing(existing)) => {
                unsaved.discard().await;
                (existing, false)
            }
            Ok(PartnerAttachmentAdded::LimitReached) => {
                unsaved.discard().await;
                return Err(limit_reached().into());
            }
            Ok(PartnerAttachmentAdded::ContractGone) => {
                unsaved.discard().await;
                return Err(UseCaseError::NotFound("partner_contract"));
            }
            Err(error) => {
                unsaved.discard().await;
                return Err(error.into());
            }
        };
        let data = view_of(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            &contract,
            saved.id(),
        )
        .await?;
        Ok(SendPartnerAttachmentResponse { data, created })
    }
}
