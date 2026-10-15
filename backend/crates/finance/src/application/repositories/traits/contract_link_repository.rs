use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::contract_link::ContractLink;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContractLinkFilter {
    pub sale_contract_id: Option<Uuid>,
    pub purchase_contract_id: Option<Uuid>,
}

#[async_trait]
pub trait ContractLinkRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractLink>, RepositoryError>;

    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractLink>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ContractLinkFilter,
        page: &PageRequest,
    ) -> Result<Page<ContractLink>, RepositoryError>;
}
