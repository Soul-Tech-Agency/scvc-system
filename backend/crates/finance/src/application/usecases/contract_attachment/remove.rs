use std::sync::Arc;

use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{check_removed, delete_objects, removal_action, removes_from_closed};
use crate::application::usecases::Repositories;
use crate::application::usecases::contract::find_even_removed;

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
        actor.require("contract:update")?;
        let contract =
            find_even_removed(&self.repositories, actor.company_id(), request.contract_id).await?;
        let all = self
            .repositories
            .contract_attachments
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
        let outcome = self
            .repositories
            .contract_attachments
            .mark_removed(&attachment, action, removes_from_closed(actor))
            .await?;
        check_removed(outcome)?;
        delete_objects(&*self.file_storage, &attachment).await;
        Ok(())
    }
}
