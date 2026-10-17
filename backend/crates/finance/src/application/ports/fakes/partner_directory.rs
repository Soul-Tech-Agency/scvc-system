use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::partner_directory::{PartnerDirectory, PartnerPaymentAccount};

#[derive(Default)]
pub struct FakePartnerDirectory {
    partners: Mutex<HashMap<(Uuid, Uuid), String>>,
    payment_accounts: Mutex<HashMap<(Uuid, Uuid), PartnerPaymentAccount>>,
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
