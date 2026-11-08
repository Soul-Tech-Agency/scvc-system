use std::sync::Arc;

use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::system_name;
use crate::application::usecases::Repositories;
use crate::application::usecases::contract_attachment::get_file::GetContractAttachmentFileResponse;
use crate::application::usecases::partner_contract::{READ, find_contract, require_member};

pub struct GetPartnerAttachmentFileRequest {
    pub contract_id: Uuid,
    pub attachment_id: Uuid,
    pub preview: bool,
}

pub struct GetPartnerAttachmentFileUseCase {
    repositories: Repositories,
    file_storage: Arc<dyn FileStorage>,
}

impl GetPartnerAttachmentFileUseCase {
    pub fn new(repositories: Repositories, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            repositories,
            file_storage,
        }
    }

    /// The same answer as a company contract's attachment file, so the route reuses its headers.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPartnerAttachmentFileRequest,
    ) -> Result<GetContractAttachmentFileResponse, UseCaseError> {
        require_member(actor, READ)?;
        let contract =
            find_contract(&self.repositories, actor.company_id(), request.contract_id).await?;
        let all = self
            .repositories
            .partner_contract_attachments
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
                .file()
                .preview_key()
                .ok_or(UseCaseError::NotFound("attachment"))?
        } else {
            attachment.file().key()
        };
        let file = self
            .file_storage
            .get(&key)
            .await?
            .ok_or(UseCaseError::NotFound("attachment"))?;
        Ok(GetContractAttachmentFileResponse {
            file_name: system_name(&contract, &all, &attachment),
            data: attachment.file().clone(),
            file,
        })
    }
}
