use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::storage::{FileStorage, StoredFile};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_attachment::{ContractAttachment, position_of};

pub struct AttachmentView {
    pub attachment: ContractAttachment,
    pub file_name: String,
    pub names: HashMap<Uuid, String>,
}

pub async fn attachment_view(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    contract: &Contract,
    attachment: ContractAttachment,
) -> Result<AttachmentView, UseCaseError> {
    let all = repositories
        .contract_attachments
        .of_contracts(company_id, &[contract.id()])
        .await?;
    let file_name = attachment.file_name(contract.number(), position_of(&all, attachment.id()));
    let mut user_ids = vec![attachment.uploaded_by()];
    user_ids.extend(attachment.removal().map(|removal| removal.removed_by));
    let names = ports.members.names(company_id, &user_ids).await?;
    Ok(AttachmentView {
        attachment,
        file_name,
        names,
    })
}

pub struct GetContractAttachmentFileRequest {
    pub contract_id: Uuid,
    pub attachment_id: Uuid,
    pub preview: bool,
}

pub struct GetContractAttachmentFileResponse {
    pub data: ContractAttachment,
    pub file_name: String,
    pub file: StoredFile,
}

pub struct GetContractAttachmentFileUseCase {
    repositories: Repositories,
    file_storage: Arc<dyn FileStorage>,
}

impl GetContractAttachmentFileUseCase {
    pub fn new(repositories: Repositories, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            repositories,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetContractAttachmentFileRequest,
    ) -> Result<GetContractAttachmentFileResponse, UseCaseError> {
        actor.require("contract:read")?;
        let contract = self
            .repositories
            .contracts
            .find(actor.company_id(), request.contract_id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        let all = self
            .repositories
            .contract_attachments
            .of_contracts(actor.company_id(), &[contract.id()])
            .await?;
        let attachment = all
            .iter()
            .find(|attachment| attachment.id() == request.attachment_id)
            .filter(|attachment| !attachment.is_removed())
            .cloned()
            .ok_or(UseCaseError::NotFound("attachment"))?;
        let key = if request.preview {
            attachment
                .preview_key()
                .ok_or(UseCaseError::NotFound("attachment"))?
        } else {
            attachment.key()
        };
        let file = self
            .file_storage
            .get(&key)
            .await?
            .ok_or(UseCaseError::NotFound("attachment"))?;
        let file_name = attachment.file_name(contract.number(), position_of(&all, attachment.id()));
        Ok(GetContractAttachmentFileResponse {
            data: attachment,
            file_name,
            file,
        })
    }
}
