use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::assistant_companies::{AssistantCompany, AssistantCompanyDirectory};

#[derive(Default)]
pub struct FakeAssistantCompanyDirectory {
    companies: Mutex<HashMap<Uuid, Vec<AssistantCompany>>>,
}

impl FakeAssistantCompanyDirectory {
    pub fn with(user_id: Uuid, companies: Vec<AssistantCompany>) -> Self {
        Self {
            companies: Mutex::new(HashMap::from([(user_id, companies)])),
        }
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
}
