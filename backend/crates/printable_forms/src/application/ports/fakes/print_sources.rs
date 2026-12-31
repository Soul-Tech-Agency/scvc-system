use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::print_sources::{
    CompanyPrintSource, ContractPick, ContractPicker, ContractPrintSource, PartnerPrintSource,
};
use crate::enterprise::value_objects::print_sources::{
    CompanyPrint, ContractKind, ContractPrint, PartnerPrint,
};

#[derive(Debug, Default)]
pub struct FakePrintSources {
    pub companies: Mutex<HashMap<Uuid, CompanyPrint>>,
    pub partners: Mutex<HashMap<(Uuid, Uuid), PartnerPrint>>,
    pub contracts: Mutex<HashMap<(Uuid, Uuid), ContractPrint>>,
    pub record_reads: Mutex<usize>,
}

impl FakePrintSources {
    pub fn with_company(self, company_id: Uuid, company: CompanyPrint) -> Self {
        self.companies.lock().unwrap().insert(company_id, company);
        self
    }

    pub fn with_partner(self, company_id: Uuid, partner: PartnerPrint) -> Self {
        self.partners
            .lock()
            .unwrap()
            .insert((company_id, partner.id), partner);
        self
    }

    pub fn with_contract(self, company_id: Uuid, contract: ContractPrint) -> Self {
        self.contracts
            .lock()
            .unwrap()
            .insert((company_id, contract.id), contract);
        self
    }

    pub fn record_reads(&self) -> usize {
        *self.record_reads.lock().unwrap()
    }

    pub fn change_contract(
        &self,
        company_id: Uuid,
        id: Uuid,
        change: impl FnOnce(&mut ContractPrint),
    ) {
        if let Some(contract) = self.contracts.lock().unwrap().get_mut(&(company_id, id)) {
            change(contract);
        }
    }
}

#[async_trait]
impl CompanyPrintSource for FakePrintSources {
    async fn find(&self, company_id: Uuid) -> Result<Option<CompanyPrint>, UseCaseError> {
        Ok(self.companies.lock().unwrap().get(&company_id).cloned())
    }
}

#[async_trait]
impl PartnerPrintSource for FakePrintSources {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<PartnerPrint>, UseCaseError> {
        *self.record_reads.lock().unwrap() += 1;
        Ok(self
            .partners
            .lock()
            .unwrap()
            .get(&(company_id, id))
            .cloned())
    }
}

#[async_trait]
impl ContractPrintSource for FakePrintSources {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractPrint>, UseCaseError> {
        *self.record_reads.lock().unwrap() += 1;
        Ok(self
            .contracts
            .lock()
            .unwrap()
            .get(&(company_id, id))
            .cloned())
    }
}

#[async_trait]
impl ContractPicker for FakePrintSources {
    async fn search(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        _search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<ContractPick>, UseCaseError> {
        *self.record_reads.lock().unwrap() += 1;
        let mut items: Vec<ContractPick> = self
            .contracts
            .lock()
            .unwrap()
            .iter()
            .filter(|((company, _), contract)| {
                *company == company_id && contract.kind == kind && !contract.removed
            })
            .map(|(_, contract)| ContractPick {
                id: contract.id,
                number: contract.number.clone(),
                partner_id: None,
                partner_name: None,
                product_name: contract.product_name.clone(),
                harvest_name: contract.harvest_name.clone(),
                quantity_grams: contract.quantity_grams,
                agreed_value: contract
                    .total_value
                    .filter(|_| contract.quantity_grams.is_none()),
                closed: contract.closed,
                created_at: contract.created_at,
            })
            .collect();
        items.sort_by_key(|pick| std::cmp::Reverse((pick.created_at, pick.id)));
        let total = items.len() as i64;
        Ok(Page {
            items: items
                .into_iter()
                .skip(page.offset() as usize)
                .take(page.limit() as usize)
                .collect(),
            total,
        })
    }
}
