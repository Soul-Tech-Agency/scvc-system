use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;
use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;

#[derive(Default)]
pub struct FakeCustomerTaxProfileRepository {
    profiles: Mutex<Vec<CustomerTaxProfile>>,
    used: Mutex<HashSet<Uuid>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeCustomerTaxProfileRepository {
    pub fn with(profiles: Vec<CustomerTaxProfile>) -> Self {
        Self {
            profiles: Mutex::new(profiles),
            ..Self::default()
        }
    }

    pub fn used_by(self, id: Uuid) -> Self {
        self.used.lock().unwrap().insert(id);
        self
    }

    pub fn stored(&self, id: Uuid) -> Option<CustomerTaxProfile> {
        self.all().into_iter().find(|profile| profile.id() == id)
    }

    pub fn all(&self) -> Vec<CustomerTaxProfile> {
        self.profiles.lock().unwrap().clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    fn conflicts(stored: &CustomerTaxProfile, other: &CustomerTaxProfile) -> bool {
        stored.id() != other.id()
            && stored.company_id() == other.company_id()
            && !stored.is_removed()
            && !other.is_removed()
            && (stored.name() == other.name()
                || (stored.system_key().is_some() && stored.system_key() == other.system_key()))
    }
}

#[async_trait]
impl CustomerTaxProfileRepository for FakeCustomerTaxProfileRepository {
    async fn system_keys(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<SystemTaxProfile>, RepositoryError> {
        Ok(self
            .all()
            .iter()
            .filter(|profile| profile.company_id() == company_id)
            .filter_map(CustomerTaxProfile::system_key)
            .collect())
    }

    async fn register_defaults(
        &self,
        profiles: &[CustomerTaxProfile],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        for (profile, action) in profiles.iter().zip(actions) {
            let mut stored = self.profiles.lock().unwrap();
            if stored.iter().any(|other| Self::conflicts(other, profile)) {
                continue;
            }
            stored.push(profile.clone());
            drop(stored);
            self.actions.lock().unwrap().push(action.clone());
        }
        Ok(())
    }

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CustomerTaxProfile>, RepositoryError> {
        Ok(self.all().into_iter().find(|profile| {
            profile.company_id() == company_id && profile.id() == id && !profile.is_removed()
        }))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CustomerTaxProfile>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|profile| profile.company_id() == company_id && ids.contains(&profile.id()))
            .collect())
    }

    async fn system(
        &self,
        company_id: Uuid,
        key: SystemTaxProfile,
    ) -> Result<Option<CustomerTaxProfile>, RepositoryError> {
        Ok(self.all().into_iter().find(|profile| {
            profile.company_id() == company_id
                && profile.system_key() == Some(key)
                && !profile.is_removed()
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CustomerTaxProfile>, RepositoryError> {
        let mut profiles: Vec<CustomerTaxProfile> = self
            .all()
            .into_iter()
            .filter(|profile| profile.company_id() == company_id && !profile.is_removed())
            .collect();
        profiles.sort_by(|a, b| (a.name(), a.id()).cmp(&(b.name(), b.id())));
        Ok(paginate(profiles, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.all().iter().any(|profile| {
            profile.company_id() == company_id
                && !profile.is_removed()
                && profile.name() == name
                && Some(profile.id()) != except
        }))
    }

    async fn in_use(&self, _company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.used.lock().unwrap().contains(&id))
    }

    async fn register(
        &self,
        profile: &CustomerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut profiles = self.profiles.lock().unwrap();
        if profiles
            .iter()
            .any(|stored| stored.id() == profile.id() || Self::conflicts(stored, profile))
        {
            return Err(RepositoryError::Conflict(
                "fiscal.customer_tax_profiles".to_string(),
            ));
        }
        profiles.push(profile.clone());
        drop(profiles);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn save(
        &self,
        profile: &CustomerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut profiles = self.profiles.lock().unwrap();
        let Some(index) = profiles.iter().position(|stored| {
            stored.id() == profile.id() && stored.company_id() == profile.company_id()
        }) else {
            return Err(RepositoryError::Conflict(
                "fiscal.customer_tax_profiles".to_string(),
            ));
        };
        if profiles
            .iter()
            .any(|stored| Self::conflicts(stored, profile))
            || (profile.is_removed()
                && !profiles[index].is_removed()
                && self.used.lock().unwrap().contains(&profile.id()))
        {
            return Err(RepositoryError::Conflict(
                "fiscal.customer_tax_profiles".to_string(),
            ));
        }
        profiles[index] = profile.clone();
        drop(profiles);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }
}
