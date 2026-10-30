use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::contract_attachment::ContractAttachment;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentAdded {
    Added,
    Existing(ContractAttachment),
    LimitReached,
    ContractGone,
}

#[async_trait]
pub trait ContractAttachmentRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractAttachment>, RepositoryError>;

    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractAttachment>, RepositoryError>;

    async fn is_saved(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError>;

    async fn add(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
    ) -> Result<AttachmentAdded, RepositoryError>;

    async fn mark_removed(
        &self,
        attachment: &ContractAttachment,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
