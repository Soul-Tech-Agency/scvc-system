use std::sync::Arc;

use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{delete_objects, removal_action};
use crate::application::usecases::Repositories;
use crate::application::usecases::partner_contract::{UPDATE, find_contract, require_member};

pub struct RemovePartnerAttachmentRequest {
    pub contract_id: Uuid,
    pub attachment_id: Uuid,
}

pub struct RemovePartnerAttachmentUseCase {
    repositories: Repositories,
    file_storage: Arc<dyn FileStorage>,
}

impl RemovePartnerAttachmentUseCase {
    pub fn new(repositories: Repositories, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            repositories,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePartnerAttachmentRequest,
    ) -> Result<(), UseCaseError> {
        require_member(actor, UPDATE)?;
        let removed_by = actor.caller().require_user()?;
        let contract = find_contract(&self.repositories, actor.company_id(), request.contract_id)
            .await
            .map_err(|error| match error {
                UseCaseError::NotFound(_) => UseCaseError::NotFound("attachment"),
                other => other,
            })?;
        let all = self
            .repositories
            .partner_contract_attachments
            .of_contracts(actor.company_id(), &[contract.id()])
            .await?;
        let stored = all
            .iter()
            .find(|attachment| attachment.id() == request.attachment_id)
            .filter(|attachment| !attachment.is_removed())
            .cloned()
            .ok_or(UseCaseError::NotFound("attachment"))?;

        let mut attachment = stored.clone();
        attachment.remove(removed_by);
        let action = removal_action(actor, &contract, &all, &stored, &attachment);
        if !self
            .repositories
            .partner_contract_attachments
            .mark_removed(&attachment, action)
            .await?
        {
            return Err(UseCaseError::NotFound("attachment"));
        }
        delete_objects(&*self.file_storage, &attachment).await;
        Ok(())
    }
}
