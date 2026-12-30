use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::owner_directory::OwnerDirectory;

#[derive(Default)]
pub struct FakeOwnerDirectory {
    owners: Mutex<HashSet<(Uuid, Uuid)>>,
    granted: Mutex<HashSet<(Uuid, Uuid, String)>>,
    names: Mutex<HashMap<Uuid, String>>,
}

impl FakeOwnerDirectory {
    pub fn company(&self, company_id: Uuid, name: &str) {
        self.names
            .lock()
            .unwrap()
            .insert(company_id, name.to_string());
    }

    pub fn own(&self, company_id: Uuid, user_id: Uuid) {
        self.owners.lock().unwrap().insert((company_id, user_id));
    }

    pub fn grant(&self, company_id: Uuid, user_id: Uuid, permission: &str) {
        self.granted
            .lock()
            .unwrap()
            .insert((company_id, user_id, permission.to_string()));
    }

    pub fn disown(&self, company_id: Uuid, user_id: Uuid) {
        self.owners.lock().unwrap().remove(&(company_id, user_id));
    }

    /// A company the directory answers no name for, its owners kept.
    pub fn forget_name(&self, company_id: Uuid) {
        self.names.lock().unwrap().remove(&company_id);
    }

    /// A removed company: no name, and no shared owner with anyone.
    pub fn remove_company(&self, company_id: Uuid) {
        self.names.lock().unwrap().remove(&company_id);
        self.owners
            .lock()
            .unwrap()
            .retain(|(company, _)| *company != company_id);
    }
}

#[async_trait]
impl OwnerDirectory for FakeOwnerDirectory {
    async fn is_owner(&self, company_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.owners.lock().unwrap().contains(&(company_id, user_id)))
    }

    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        let granted = (company_id, user_id, permission.to_string());
        Ok(self.is_owner(company_id, user_id).await?
            || self.granted.lock().unwrap().contains(&granted))
    }

    async fn share_an_owner(&self, one: Uuid, other: Uuid) -> Result<bool, UseCaseError> {
        let owners = self.owners.lock().unwrap();
        Ok(owners
            .iter()
            .filter(|(company, _)| *company == one)
            .any(|(_, user)| owners.contains(&(other, *user))))
    }

    async fn company_names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(self
            .names
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, _)| ids.contains(id))
            .map(|(id, name)| (*id, name.clone()))
            .collect())
    }
}
