use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;

#[derive(Default)]
pub struct FakePartnerDirectory {
    partners: Mutex<HashMap<(Uuid, Uuid), String>>,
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
}
