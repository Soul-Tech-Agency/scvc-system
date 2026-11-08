use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::partner_contract_repository::{
    OpenToDeliverQuery, PartnerContractFilter, PartnerContractLoad, PartnerContractRepository,
};
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::value_objects::contract_number::ContractNumber;

pub fn highest_sequence(contracts: &[PartnerContract], company_id: Uuid, year: i32) -> Option<i64> {
    contracts
        .iter()
        .filter(|contract| contract.company_id() == company_id)
        .filter_map(|contract| contract.number().sequence_in(year))
        .max()
}

fn loads_of(state: &State, company_id: Uuid, id: Uuid) -> Vec<PartnerContractLoad> {
    let mut loads: Vec<PartnerContractLoad> = state
        .withdrawals
        .iter()
        .filter(|withdrawal| {
            withdrawal.company_id() == company_id && withdrawal.partner_contract_id() == Some(id)
        })
        .map(|withdrawal| PartnerContractLoad {
            withdrawal_id: withdrawal.id(),
            partner_contract_id: id,
            withdrawn_on: withdrawal.withdrawn_on(),
            ticket_id: withdrawal.ticket_id(),
            quantity: withdrawal.quantity(),
            harvest_id: withdrawal.harvest_id(),
            fee_status: withdrawal.status(),
        })
        .collect();
    loads.sort_by_key(|load| (load.withdrawn_on, load.withdrawal_id));
    loads
}

fn delivered_of(state: &State, company_id: Uuid, id: Uuid) -> i64 {
    loads_of(state, company_id, id)
        .iter()
        .map(|load| load.quantity)
        .sum()
}

fn passes(contract: &PartnerContract, filter: &PartnerContractFilter) -> bool {
    filter.open.is_none_or(|open| contract.is_open() == open)
        && filter.seller_id.is_none_or(|id| contract.seller_id() == id)
        && filter.buyer_id.is_none_or(|id| contract.buyer_id() == id)
        && filter
            .product_id
            .is_none_or(|id| contract.product_id() == id)
        && filter
            .harvest_id
            .is_none_or(|id| contract.harvest_id() == id)
        && filter.number.as_deref().is_none_or(|number| {
            contract.number().as_str().to_lowercase() == number.trim().to_lowercase()
        })
}

#[async_trait]
impl PartnerContractRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerContract>, RepositoryError> {
        Ok(self
            .state()
            .partner_contracts
            .iter()
            .find(|contract| {
                contract.company_id() == company_id && contract.id() == id && !contract.is_removed()
            })
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PartnerContractFilter,
        page: &PageRequest,
    ) -> Result<Page<PartnerContract>, RepositoryError> {
        let mut contracts: Vec<PartnerContract> = self
            .state()
            .partner_contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id && !contract.is_removed())
            .filter(|contract| passes(contract, filter))
            .cloned()
            .collect();
        contracts.sort_by_key(|contract| std::cmp::Reverse((contract.created().at, contract.id())));
        Ok(paginate(contracts, page))
    }

    async fn find_all(
        &self,
        company_id: Uuid,
        filter: &PartnerContractFilter,
    ) -> Result<Vec<PartnerContract>, RepositoryError> {
        Ok(self
            .state()
            .partner_contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id && !contract.is_removed())
            .filter(|contract| passes(contract, filter))
            .cloned()
            .collect())
    }

    async fn open_pairs(
        &self,
        company_id: Uuid,
        pairs: &[(Uuid, Uuid)],
    ) -> Result<HashSet<(Uuid, Uuid)>, RepositoryError> {
        Ok(self
            .state()
            .partner_contracts
            .iter()
            .filter(|contract| {
                contract.company_id() == company_id && !contract.is_removed() && contract.is_open()
            })
            .map(|contract| (contract.seller_id(), contract.product_id()))
            .filter(|pair| pairs.contains(pair))
            .collect())
    }

    async fn delivered(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError> {
        let state = self.state();
        Ok(ids
            .iter()
            .map(|&id| (id, delivered_of(&state, company_id, id)))
            .filter(|(_, delivered)| *delivered > 0)
            .collect())
    }

    async fn numbers(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, RepositoryError> {
        Ok(self
            .state()
            .partner_contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id && ids.contains(&contract.id()))
            .map(|contract| (contract.id(), contract.number().as_str().to_string()))
            .collect())
    }

    async fn loads(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<PartnerContractLoad>, RepositoryError> {
        Ok(loads_of(&self.state(), company_id, id))
    }

    async fn highest_sequence(
        &self,
        company_id: Uuid,
        year: i32,
    ) -> Result<Option<i64>, RepositoryError> {
        Ok(highest_sequence(
            &self.state().partner_contracts,
            company_id,
            year,
        ))
    }

    async fn number_taken(
        &self,
        company_id: Uuid,
        number: &ContractNumber,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().partner_contracts.iter().any(|contract| {
            contract.company_id() == company_id
                && !contract.is_removed()
                && Some(contract.id()) != except
                && contract.number().as_str().to_lowercase() == number.as_str().to_lowercase()
        }))
    }

    async fn seller_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        let mut ids: Vec<Uuid> = self
            .state()
            .partner_contracts
            .iter()
            .filter(|contract| contract.company_id() == company_id && !contract.is_removed())
            .map(PartnerContract::seller_id)
            .collect();
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    async fn open_to_deliver(
        &self,
        company_id: Uuid,
        query: OpenToDeliverQuery,
    ) -> Result<i64, RepositoryError> {
        let state = self.state();
        Ok(state
            .partner_contracts
            .iter()
            .filter(|contract| {
                contract.company_id() == company_id
                    && !contract.is_removed()
                    && contract.is_open()
                    && contract.seller_id() == query.seller_id
                    && contract.product_id() == query.product_id
                    && contract.harvest_id() == query.harvest_id
                    && Some(contract.id()) != query.exclude_id
            })
            .map(|contract| {
                (contract.quantity() - delivered_of(&state, company_id, contract.id())).max(0)
            })
            .sum())
    }
}
