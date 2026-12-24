use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::PartnerType;
use uuid::Uuid;

use crate::application::ports::partner_directory::{
    PartnerDirectory, PartnerPaymentAccount, PartnerSummary,
};

#[derive(Default)]
pub struct FakePartnerDirectory {
    partners: Mutex<HashMap<(Uuid, Uuid), String>>,
    types: Mutex<HashMap<(Uuid, Uuid), Vec<PartnerType>>>,
    payment_accounts: Mutex<HashMap<(Uuid, Uuid), PartnerPaymentAccount>>,
    documents: Mutex<HashMap<(Uuid, Uuid), String>>,
    name_lookups: AtomicUsize,
}

impl FakePartnerDirectory {
    pub fn with(self, company_id: Uuid, partner_id: Uuid, name: &str) -> Self {
        self.set(company_id, partner_id, name);
        self
    }

    pub fn set(&self, company_id: Uuid, partner_id: Uuid, name: &str) {
        self.partners
            .lock()
            .unwrap()
            .insert((company_id, partner_id), name.to_string());
    }

    pub fn remove(&self, company_id: Uuid, partner_id: Uuid) {
        self.partners
            .lock()
            .unwrap()
            .remove(&(company_id, partner_id));
    }

    pub fn set_document(&self, company_id: Uuid, partner_id: Uuid, document: &str) {
        self.documents
            .lock()
            .unwrap()
            .insert((company_id, partner_id), document.to_string());
    }

    pub fn name_lookups(&self) -> usize {
        self.name_lookups.load(Ordering::SeqCst)
    }

    pub fn set_types(&self, company_id: Uuid, partner_id: Uuid, types: &[PartnerType]) {
        self.types
            .lock()
            .unwrap()
            .insert((company_id, partner_id), types.to_vec());
    }

    pub fn set_payment_account(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        account: PartnerPaymentAccount,
    ) {
        self.payment_accounts
            .lock()
            .unwrap()
            .insert((company_id, partner_id), account);
    }
}

#[async_trait]
impl PartnerDirectory for FakePartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self
            .partners
            .lock()
            .unwrap()
            .contains_key(&(company_id, partner_id)))
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.name_lookups.fetch_add(1, Ordering::SeqCst);
        let partners = self.partners.lock().unwrap();
        Ok(ids
            .iter()
            .filter_map(|id| {
                partners
                    .get(&(company_id, *id))
                    .map(|name| (*id, name.clone()))
            })
            .collect())
    }

    async fn types(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<PartnerType>>, UseCaseError> {
        let partners = self.partners.lock().unwrap();
        let types = self.types.lock().unwrap();
        Ok(ids
            .iter()
            .filter(|id| partners.contains_key(&(company_id, **id)))
            .map(|id| {
                (
                    *id,
                    types.get(&(company_id, *id)).cloned().unwrap_or_default(),
                )
            })
            .collect())
    }

    async fn employee_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self
            .types
            .lock()
            .unwrap()
            .iter()
            .filter(|((company, _), types)| {
                *company == company_id && types.contains(&PartnerType::Employee)
            })
            .map(|((_, partner), _)| *partner)
            .collect())
    }

    async fn summaries(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, PartnerSummary>, UseCaseError> {
        let partners = self.partners.lock().unwrap();
        let documents = self.documents.lock().unwrap();
        Ok(ids
            .iter()
            .filter_map(|id| {
                let name = partners.get(&(company_id, *id))?;
                Some((
                    *id,
                    PartnerSummary {
                        name: name.clone(),
                        document: documents.get(&(company_id, *id)).cloned(),
                    },
                ))
            })
            .collect())
    }

    async fn primary_payment_accounts(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, PartnerPaymentAccount>, UseCaseError> {
        let accounts = self.payment_accounts.lock().unwrap();
        Ok(ids
            .iter()
            .filter_map(|id| {
                accounts
                    .get(&(company_id, *id))
                    .map(|account| (*id, account.clone()))
            })
            .collect())
    }
}
