use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::partner_contract_attachment::PartnerContractAttachment;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartnerAttachmentAdded {
    Added,
    Existing(PartnerContractAttachment),
    LimitReached,
    ContractGone,
}

#[async_trait]
pub trait PartnerContractAttachmentRepository: Send + Sync {
    /// Every attachment of the contracts, removed ones included, by `(uploaded_at, id)`.
    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<PartnerContractAttachment>, RepositoryError>;

    async fn is_saved(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError>;

    /// Saves it under the contract's lock: the same bytes already attached answer `Existing`, ten
    /// attachments not removed answer `LimitReached`, a removed contract `ContractGone`.
    async fn add(
        &self,
        attachment: &PartnerContractAttachment,
        action: ActionPerformed,
    ) -> Result<PartnerAttachmentAdded, RepositoryError>;

    async fn mark_removed(
        &self,
        attachment: &PartnerContractAttachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError>;

    /// Sets or clears the load the attachment covers; `false` when it is removed or gone.
    async fn name_the_load(
        &self,
        attachment: &PartnerContractAttachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
