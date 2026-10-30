use std::sync::Arc;

use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{delete_objects, removal_action};
use crate::application::usecases::Repositories;

pub struct RemoveContractAttachmentRequest {
    pub contract_id: Uuid,
    pub attachment_id: Uuid,
}

pub struct RemoveContractAttachmentUseCase {
    repositories: Repositories,
    file_storage: Arc<dyn FileStorage>,
}

impl RemoveContractAttachmentUseCase {
    pub fn new(repositories: Repositories, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            repositories,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveContractAttachmentRequest,
    ) -> Result<(), UseCaseError> {
        let removed_by = actor.caller().require_user()?;
        let may_update = actor.has("contract:update");
        let contract = self
            .repositories
            .contracts
            .find(actor.company_id(), request.contract_id)
            .await?;
        let found = match &contract {
            Some(contract) => self
                .repositories
                .contract_attachments
                .find(actor.company_id(), contract.id(), request.attachment_id)
                .await?
                .filter(|attachment| !attachment.is_removed()),
            None => None,
        };
        let (contract, stored) = match (contract, found) {
            (Some(contract), Some(attachment))
                if may_update || attachment.uploaded_by() == removed_by =>
            {
                (contract, attachment)
            }
            (_, None) if may_update => return Err(UseCaseError::NotFound("attachment")),
            _ => return Err(UseCaseError::Forbidden("contract:update")),
        };

        let mut attachment = stored.clone();
        attachment.remove(removed_by);
        let action = removal_action(actor, &contract, &stored, &attachment);
        if !self
            .repositories
            .contract_attachments
            .mark_removed(&attachment, action)
            .await?
        {
            return Err(UseCaseError::NotFound("attachment"));
        }
        delete_objects(&*self.file_storage, &attachment).await;
        Ok(())
    }
}
