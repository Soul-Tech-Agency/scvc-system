use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::partner_contract_attachment_repository::{
    PartnerAttachmentAdded, PartnerContractAttachmentRepository,
};
use crate::enterprise::entities::contract_attachment::LIMIT;
use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;

#[async_trait]
impl PartnerContractAttachmentRepository for FakeFinance {
    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<PartnerContractAttachment>, RepositoryError> {
        let mut attachments: Vec<PartnerContractAttachment> = self
            .state()
            .partner_contract_attachments
            .iter()
            .filter(|attachment| {
                attachment.company_id() == company_id
                    && contract_ids.contains(&attachment.partner_contract_id())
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
        Ok(self
            .state()
            .partner_contract_attachments
            .iter()
            .any(|attachment| {
                attachment.company_id() == company_id
                    && attachment.partner_contract_id() == contract_id
                    && attachment.id() == id
            }))
    }

    async fn add(
        &self,
        attachment: &PartnerContractAttachment,
        action: ActionPerformed,
    ) -> Result<PartnerAttachmentAdded, RepositoryError> {
        let mut state = self.state();
        let live = state.partner_contracts.iter().any(|contract| {
            contract.company_id() == attachment.company_id()
                && contract.id() == attachment.partner_contract_id()
                && !contract.is_removed()
        });
        if !live {
            return Ok(PartnerAttachmentAdded::ContractGone);
        }
        let kept: Vec<&PartnerContractAttachment> = state
            .partner_contract_attachments
            .iter()
            .filter(|stored| {
                stored.partner_contract_id() == attachment.partner_contract_id()
                    && !stored.is_removed()
            })
            .collect();
        if let Some(same) = kept
            .iter()
            .find(|stored| stored.file().sha256() == attachment.file().sha256())
        {
            return Ok(PartnerAttachmentAdded::Existing((*same).clone()));
        }
        if kept.len() >= LIMIT {
            return Ok(PartnerAttachmentAdded::LimitReached);
        }
        state.partner_contract_attachments.push(attachment.clone());
        state.actions.push(action);
        Ok(PartnerAttachmentAdded::Added)
    }

    async fn mark_removed(
        &self,
        attachment: &PartnerContractAttachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        let Some(stored) = state
            .partner_contract_attachments
            .iter_mut()
            .find(|stored| {
                stored.company_id() == attachment.company_id()
                    && stored.id() == attachment.id()
                    && !stored.is_removed()
            })
        else {
            return Ok(false);
        };
        *stored = attachment.clone();
        state.actions.push(action);
        Ok(true)
    }

    async fn name_the_load(
        &self,
        attachment: &PartnerContractAttachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        let Some(stored) = state
            .partner_contract_attachments
            .iter_mut()
            .find(|stored| {
                stored.company_id() == attachment.company_id()
                    && stored.id() == attachment.id()
                    && !stored.is_removed()
            })
        else {
            return Ok(false);
        };
        *stored = attachment.clone();
        state.actions.push(action);
        Ok(true)
    }
}
