use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::contract_attachment_repository::{
    AttachmentAdded, ContractAttachmentRepository,
};
use crate::enterprise::entities::contract_attachment::{ContractAttachment, LIMIT};

#[async_trait]
impl ContractAttachmentRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractAttachment>, RepositoryError> {
        Ok(self
            .state()
            .contract_attachments
            .iter()
            .find(|attachment| {
                attachment.company_id() == company_id
                    && attachment.contract_id() == contract_id
                    && attachment.id() == id
            })
            .cloned())
    }

    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractAttachment>, RepositoryError> {
        let mut attachments: Vec<ContractAttachment> = self
            .state()
            .contract_attachments
            .iter()
            .filter(|attachment| {
                attachment.company_id() == company_id
                    && contract_ids.contains(&attachment.contract_id())
            })
            .cloned()
            .collect();
        attachments.sort_by_key(|attachment| (attachment.uploaded_at(), attachment.id()));
        Ok(attachments)
    }

    async fn is_saved(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(self.find(company_id, contract_id, id).await?.is_some())
    }

    async fn add(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
    ) -> Result<AttachmentAdded, RepositoryError> {
        let mut state = self.state();
        let live = state.contracts.iter().any(|contract| {
            contract.company_id() == attachment.company_id()
                && contract.id() == attachment.contract_id()
                && !contract.is_removed()
        });
        if !live {
            return Ok(AttachmentAdded::ContractGone);
        }
        let kept: Vec<&ContractAttachment> = state
            .contract_attachments
            .iter()
            .filter(|stored| {
                stored.contract_id() == attachment.contract_id() && !stored.is_removed()
            })
            .collect();
        if let Some(same) = kept
            .iter()
            .find(|stored| stored.sha256() == attachment.sha256())
        {
            return Ok(AttachmentAdded::Existing((*same).clone()));
        }
        if kept.len() >= LIMIT {
            return Ok(AttachmentAdded::LimitReached);
        }
        state.contract_attachments.push(attachment.clone());
        state.actions.push(action);
        Ok(AttachmentAdded::Added)
    }

    async fn mark_removed(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        let Some(stored) = state.contract_attachments.iter_mut().find(|stored| {
            stored.company_id() == attachment.company_id()
                && stored.id() == attachment.id()
                && !stored.is_removed()
        }) else {
            return Ok(false);
        };
        *stored = attachment.clone();
        state.actions.push(action);
        Ok(true)
    }
}
