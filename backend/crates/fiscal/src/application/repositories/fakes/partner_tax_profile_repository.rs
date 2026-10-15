use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::partner_tax_profile_repository::PartnerTaxProfileRepository;
use crate::enterprise::entities::partner_tax_profile::PartnerTaxProfile;

#[derive(Default)]
pub struct FakePartnerTaxProfileRepository {
    profiles: Mutex<Vec<PartnerTaxProfile>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakePartnerTaxProfileRepository {
    pub fn with(profiles: Vec<PartnerTaxProfile>) -> Self {
        Self {
            profiles: Mutex::new(profiles),
            ..Self::default()
        }
    }

    pub fn all(&self) -> Vec<PartnerTaxProfile> {
        self.profiles.lock().unwrap().clone()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }
}

#[async_trait]
impl PartnerTaxProfileRepository for FakePartnerTaxProfileRepository {
    async fn find(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Option<PartnerTaxProfile>, RepositoryError> {
        Ok(self.all().into_iter().find(|profile| {
            profile.company_id() == company_id && profile.partner_id() == partner_id
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        profile_id: Option<Uuid>,
        page: &PageRequest,
    ) -> Result<Page<PartnerTaxProfile>, RepositoryError> {
        let mut profiles: Vec<PartnerTaxProfile> = self
            .all()
            .into_iter()
            .filter(|profile| profile.company_id() == company_id)
            .filter(|profile| profile_id.is_none_or(|id| profile.profile_id() == id))
            .collect();
        profiles.sort_by_key(PartnerTaxProfile::partner_id);
        Ok(paginate(profiles, page))
    }

    async fn set(
        &self,
        profile: &PartnerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut profiles = self.profiles.lock().unwrap();
        profiles.retain(|stored| {
            (stored.company_id(), stored.partner_id())
                != (profile.company_id(), profile.partner_id())
        });
        profiles.push(*profile);
        drop(profiles);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn clear(
        &self,
        profile: &PartnerTaxProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut profiles = self.profiles.lock().unwrap();
        profiles.retain(|stored| {
            (stored.company_id(), stored.partner_id())
                != (profile.company_id(), profile.partner_id())
        });
        drop(profiles);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }
}
