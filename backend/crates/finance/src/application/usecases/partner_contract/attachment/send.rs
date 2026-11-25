use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{ByteStream, FileStorage};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{PartnerAttachmentView, action, attachment_state, system_name, view_of};
use crate::application::repositories::traits::partner_contract_attachment_repository::{
    PartnerAttachmentAdded, PartnerContractAttachmentRepository,
};
use crate::application::usecases::contract_attachment::parent::{
    AttachmentParent, ParentAttachmentAdded, SendAttachmentRequest, SendAttachmentUseCase,
    ensure_room,
};
use crate::application::usecases::contract_attachment::send::SavedProbe;
use crate::application::usecases::partner_contract::{UPDATE, find_contract, require_member};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::contract_attachment::ContractAttachment;
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;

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

struct PartnerParent<'a> {
    contract: &'a PartnerContract,
    attachments: &'a Arc<dyn PartnerContractAttachmentRepository>,
}

#[async_trait]
impl AttachmentParent for PartnerParent<'_> {
    type Attachment = PartnerContractAttachment;

    fn id(&self) -> Uuid {
        self.contract.id()
    }

    fn not_found(&self) -> UseCaseError {
        UseCaseError::NotFound("partner_contract")
    }

    fn probe(&self) -> Arc<dyn SavedProbe> {
        Arc::new(PartnerProbe(self.attachments.clone()))
    }

    fn is_removed(attachment: &PartnerContractAttachment) -> bool {
        attachment.is_removed()
    }

    fn attachment(&self, file: ContractAttachment) -> PartnerContractAttachment {
        PartnerContractAttachment::new(file, None)
    }

    async fn attachments(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<PartnerContractAttachment>, RepositoryError> {
        self.attachments
            .of_contracts(company_id, &[self.contract.id()])
            .await
    }

    fn created(
        &self,
        actor: &Actor,
        all: &[PartnerContractAttachment],
        attachment: &PartnerContractAttachment,
    ) -> ActionPerformed {
        let file_name = system_name(self.contract, all, attachment);
        action(
            actor,
            "finance.partner_contract_attachment.create",
            self.contract,
            None,
            attachment_state(attachment, &file_name),
            attachment.id(),
        )
    }

    async fn add(
        &self,
        attachment: &PartnerContractAttachment,
        action: ActionPerformed,
    ) -> Result<ParentAttachmentAdded<PartnerContractAttachment>, RepositoryError> {
        Ok(match self.attachments.add(attachment, action).await? {
            PartnerAttachmentAdded::Added => ParentAttachmentAdded::Added,
            PartnerAttachmentAdded::Existing(existing) => ParentAttachmentAdded::Existing(existing),
            PartnerAttachmentAdded::LimitReached => ParentAttachmentAdded::LimitReached,
            PartnerAttachmentAdded::ContractGone => ParentAttachmentAdded::ParentGone,
        })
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

    fn parent<'a>(&'a self, contract: &'a PartnerContract) -> PartnerParent<'a> {
        PartnerParent {
            contract,
            attachments: &self.repositories.partner_contract_attachments,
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
        ensure_room(&self.parent(&contract), actor.company_id()).await?;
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
        let sent = SendAttachmentUseCase::new(self.file_storage.clone())
            .handle(
                actor,
                SendAttachmentRequest {
                    parent: &self.parent(&contract),
                    uploaded_by,
                    body: request.body,
                    original_name: None,
                },
            )
            .await?;
        let data = view_of(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            &contract,
            sent.data.id(),
        )
        .await?;
        Ok(SendPartnerAttachmentResponse {
            data,
            created: sent.created,
        })
    }
}
