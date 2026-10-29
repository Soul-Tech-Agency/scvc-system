use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::assistant_companies::{
    AssistantCompany, AssistantCompanyDirectory, AssistantCompanyName,
};

#[derive(Default)]
pub struct FakeAssistantCompanyDirectory {
    companies: Mutex<HashMap<Uuid, Vec<AssistantCompany>>>,
    names: Mutex<HashMap<Uuid, String>>,
}

impl FakeAssistantCompanyDirectory {
    pub fn with(user_id: Uuid, companies: Vec<AssistantCompany>) -> Self {
        Self {
            companies: Mutex::new(HashMap::from([(user_id, companies)])),
            ..Self::default()
        }
    }

    pub fn name(&self, company_id: Uuid, name: &str) {
        self.names
            .lock()
            .unwrap()
            .insert(company_id, name.to_string());
    }
}

#[async_trait]
impl AssistantCompanyDirectory for FakeAssistantCompanyDirectory {
    async fn companies_of(&self, user_id: Uuid) -> Result<Vec<AssistantCompany>, UseCaseError> {
        Ok(self
            .companies
            .lock()
            .unwrap()
            .get(&user_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn company_names(
        &self,
        company_ids: &[Uuid],
    ) -> Result<Vec<AssistantCompanyName>, UseCaseError> {
        let names = self.names.lock().unwrap();
        Ok(company_ids
            .iter()
            .filter_map(|company_id| {
                Some(AssistantCompanyName {
                    company_id: *company_id,
                    name: names.get(company_id)?.clone(),
                })
            })
            .collect())
    }
}
