use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;

#[derive(Default)]
pub struct FakePartnerDirectory {
    partners: Mutex<Vec<(Uuid, Uuid, String)>>,
}

impl FakePartnerDirectory {
    pub fn add(&self, company_id: Uuid, name: &str) -> Uuid {
        let id = Uuid::now_v7();
        self.partners
            .lock()
            .unwrap()
            .push((company_id, id, name.to_string()));
        id
    }
}

#[async_trait]
impl PartnerDirectory for FakePartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self
            .partners
            .lock()
            .unwrap()
            .iter()
            .any(|(company, id, _)| *company == company_id && *id == partner_id))
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(self
            .partners
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, id, _)| *company == company_id && ids.contains(id))
            .map(|(_, id, name)| (*id, name.clone()))
            .collect())
    }
}
