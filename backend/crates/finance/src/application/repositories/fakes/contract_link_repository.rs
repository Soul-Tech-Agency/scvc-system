use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::contract_link_repository::{
    ContractLinkFilter, ContractLinkRepository,
};
use crate::enterprise::entities::contract_link::ContractLink;

#[async_trait]
impl ContractLinkRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractLink>, RepositoryError> {
        Ok(self
            .state()
            .links
            .iter()
            .find(|link| link.company_id() == company_id && link.id() == id)
            .cloned())
    }

    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractLink>, RepositoryError> {
        let mut links: Vec<ContractLink> = self
            .state()
            .links
            .iter()
            .filter(|link| {
                link.company_id() == company_id && contract_ids.iter().any(|id| link.touches(*id))
            })
            .cloned()
            .collect();
        links.sort_by_key(|link| (link.created_at(), link.id()));
        Ok(links)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ContractLinkFilter,
        page: &PageRequest,
    ) -> Result<Page<ContractLink>, RepositoryError> {
        let mut links: Vec<ContractLink> = self
            .state()
            .links
            .iter()
            .filter(|link| link.company_id() == company_id)
            .filter(|link| {
                filter
                    .sale_contract_id
                    .is_none_or(|id| link.sale_contract_id() == id)
                    && filter
                        .purchase_contract_id
                        .is_none_or(|id| link.purchase_contract_id() == id)
            })
            .cloned()
            .collect();
        links.sort_by_key(|link| std::cmp::Reverse((link.created_at(), link.id())));
        Ok(paginate(links, page))
    }
}
