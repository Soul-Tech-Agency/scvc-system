use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::member_directory::MemberDirectory;

#[derive(Default)]
pub struct FakeMemberDirectory {
    names: Mutex<HashMap<Uuid, String>>,
    approvers: Mutex<Vec<(Uuid, Uuid)>>,
}

impl FakeMemberDirectory {
    pub fn named(&self, user_id: Uuid, name: &str) {
        self.names.lock().unwrap().insert(user_id, name.to_string());
    }

    pub fn approver(&self, company_id: Uuid, user_id: Uuid) {
        self.approvers.lock().unwrap().push((company_id, user_id));
    }
}

#[async_trait]
impl MemberDirectory for FakeMemberDirectory {
    async fn names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let names = self.names.lock().unwrap();
        Ok(ids
            .iter()
            .filter_map(|id| names.get(id).map(|name| (*id, name.clone())))
            .collect())
    }

    async fn approvers(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self
            .approvers
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, _)| *company == company_id)
            .map(|(_, user)| *user)
            .collect())
    }
}
