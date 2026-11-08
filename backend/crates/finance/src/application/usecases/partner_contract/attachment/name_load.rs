use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PartnerAttachmentView, action, attachment_state, system_name, view_of};
use crate::application::usecases::partner_contract::{UPDATE, find_contract, require_member};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::partner_contract_attachment::not_linked;

pub struct NamePartnerAttachmentLoadRequest {
    pub contract_id: Uuid,
    pub attachment_id: Uuid,
    /// The load the file covers; `None` clears it.
    pub withdrawal_id: Option<Uuid>,
}

pub struct NamePartnerAttachmentLoadUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl NamePartnerAttachmentLoadUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: NamePartnerAttachmentLoadRequest,
    ) -> Result<PartnerAttachmentView, UseCaseError> {
        require_member(actor, UPDATE)?;
        actor.caller().require_user()?;
        let contract =
            find_contract(&self.repositories, actor.company_id(), request.contract_id).await?;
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

        if let Some(withdrawal_id) = request.withdrawal_id {
            let withdrawal = self
                .repositories
                .withdrawals
                .find(actor.company_id(), withdrawal_id)
                .await?
                .ok_or(UseCaseError::NotFound("withdrawal"))?;
            if withdrawal.partner_contract_id() != Some(contract.id()) {
                return Err(not_linked().into());
            }
        }
        if stored.withdrawal_id() != request.withdrawal_id {
            let mut attachment = stored.clone();
            attachment.name_the_load(request.withdrawal_id);
            let file_name = system_name(&contract, &all, &stored);
            let performed = action(
                actor,
                "finance.partner_contract_attachment.update",
                &contract,
                Some(attachment_state(&stored, &file_name)),
                attachment_state(&attachment, &file_name),
                attachment.id(),
            );
            if !self
                .repositories
                .partner_contract_attachments
                .name_the_load(&attachment, performed)
                .await?
            {
                return Err(UseCaseError::NotFound("attachment"));
            }
        }
        view_of(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            &contract,
            request.attachment_id,
        )
        .await
    }
}
