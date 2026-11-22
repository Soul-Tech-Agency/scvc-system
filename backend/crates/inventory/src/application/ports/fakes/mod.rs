use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Document;
use uuid::Uuid;

use super::company_directory::CompanyDirectory;
use super::membership_directory::MembershipDirectory;
use super::partner_directory::PartnerDirectory;

#[derive(Default)]
pub(crate) struct Directory {
    pub(crate) partners: HashSet<(Uuid, Uuid)>,
    pub(crate) removed_partners: HashSet<(Uuid, Uuid)>,
    pub(crate) grants: HashSet<(Uuid, Uuid, String)>,
    pub(crate) documents: HashMap<Uuid, Document>,
}

#[derive(Default)]
pub(crate) struct FakeDirectory {
    state: Mutex<Directory>,
}

impl FakeDirectory {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, Directory> {
        self.state.lock().unwrap()
    }

    pub(crate) fn add_partner(&self, company_id: Uuid, partner_id: Uuid) {
        self.state().partners.insert((company_id, partner_id));
    }

    pub(crate) fn remove_partner(&self, company_id: Uuid, partner_id: Uuid) {
        let mut state = self.state();
        if state.partners.remove(&(company_id, partner_id)) {
            state.removed_partners.insert((company_id, partner_id));
        }
    }

    pub(crate) fn purge_partner(&self, company_id: Uuid, partner_id: Uuid) {
        let mut state = self.state();
        state.partners.remove(&(company_id, partner_id));
        state.removed_partners.remove(&(company_id, partner_id));
    }

    pub(crate) fn allow(&self, company_id: Uuid, user_id: Uuid, permission: &str) {
        self.state()
            .grants
            .insert((company_id, user_id, permission.to_string()));
    }

    pub(crate) fn add_company(&self, company_id: Uuid, document: &str) {
        self.state()
            .documents
            .insert(company_id, Document::new(document).unwrap());
    }
}

#[async_trait]
impl PartnerDirectory for FakeDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.state().partners.contains(&(company_id, partner_id)))
    }

    async fn exists_including_removed(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let state = self.state();
        Ok(state.partners.contains(&(company_id, partner_id))
            || state.removed_partners.contains(&(company_id, partner_id)))
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let state = self.state();
        Ok(ids
            .iter()
            .filter(|id| state.partners.contains(&(company_id, **id)))
            .map(|id| (*id, id.to_string()))
            .collect())
    }
}

#[async_trait]
impl MembershipDirectory for FakeDirectory {
    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        Ok(self
            .state()
            .grants
            .contains(&(company_id, user_id, permission.to_string())))
    }
}

#[async_trait]
impl CompanyDirectory for FakeDirectory {
    async fn documents(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, Document>, UseCaseError> {
        let state = self.state();
        Ok(ids
            .iter()
            .filter_map(|id| state.documents.get(id).map(|d| (*id, d.clone())))
            .collect())
    }
}
