use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use uuid::Uuid;

use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;

use crate::application::repositories::traits::fiscal_profile_repository::{
    CertificateExpiry, CounterLocks, FiscalProfileRepository,
};
use crate::enterprise::entities::fiscal_profile::{FiscalProfile, ProfileData};

#[derive(Default)]
pub struct FakeFiscalProfileRepository {
    profiles: Mutex<Vec<FiscalProfile>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
    failing_warnings: Mutex<Vec<Uuid>>,
    locks: Mutex<CounterLocks>,
}

impl FakeFiscalProfileRepository {
    pub fn with(profiles: Vec<FiscalProfile>) -> Self {
        Self {
            profiles: Mutex::new(profiles),
            ..Self::default()
        }
    }

    pub fn failing_the_warning_of(self, company_id: Uuid) -> Self {
        self.failing_warnings.lock().unwrap().push(company_id);
        self
    }

    pub fn stored(&self, company_id: Uuid) -> Option<FiscalProfile> {
        self.profiles
            .lock()
            .unwrap()
            .iter()
            .find(|profile| profile.company_id() == company_id)
            .cloned()
    }

    pub fn change_series(&self, company_id: Uuid, series: i32) {
        let mut profiles = self.profiles.lock().unwrap();
        if let Some(profile) = profiles
            .iter_mut()
            .find(|profile| profile.company_id() == company_id)
        {
            let data = ProfileData {
                series: Some(series),
                next_number: None,
                next_production_number: None,
                ..profile.data()
            };
            profile.change(data).unwrap();
        }
    }

    pub fn advance(
        &self,
        company_id: Uuid,
        environment: NfeEnvironment,
        series: Option<&str>,
        expected: i64,
    ) -> bool {
        let mut profiles = self.profiles.lock().unwrap();
        let Some(profile) = profiles
            .iter_mut()
            .find(|profile| profile.company_id() == company_id)
        else {
            return false;
        };
        profile.series().map(|stored| stored.to_string()).as_deref() == series
            && profile.next_number_for(environment) == Some(expected)
            && profile.issued_number(environment).is_ok()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }
}

#[async_trait]
impl FiscalProfileRepository for FakeFiscalProfileRepository {
    async fn counter_locks(&self, _company_id: Uuid) -> Result<CounterLocks, RepositoryError> {
        Ok(*self.locks.lock().unwrap())
    }

    async fn find(&self, company_id: Uuid) -> Result<Option<FiscalProfile>, RepositoryError> {
        Ok(self.stored(company_id))
    }

    async fn certificate_expiries(&self) -> Result<Vec<CertificateExpiry>, RepositoryError> {
        Ok(self
            .profiles
            .lock()
            .unwrap()
            .iter()
            .filter_map(|profile| {
                profile.certificate().map(|certificate| CertificateExpiry {
                    company_id: profile.company_id(),
                    company_name: profile.company_name().to_string(),
                    expires_at: certificate.expires_at(),
                    last_warned_days: certificate.last_warned_days(),
                })
            })
            .collect())
    }

    async fn save(
        &self,
        profile: &FiscalProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut profiles = self.profiles.lock().unwrap();
        profiles.retain(|stored| stored.company_id() != profile.company_id());
        profiles.push(profile.clone());
        drop(profiles);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn warn(
        &self,
        warned: &CertificateExpiry,
        previous: Option<i16>,
        event: &EventEnvelope,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        if self
            .failing_warnings
            .lock()
            .unwrap()
            .contains(&warned.company_id)
        {
            return Err(RepositoryError::Unexpected("the database is down".into()));
        }
        let Some(threshold) = warned.last_warned_days else {
            return Ok(false);
        };
        let mut profiles = self.profiles.lock().unwrap();
        let Some(stored) = profiles
            .iter_mut()
            .find(|stored| stored.company_id() == warned.company_id)
        else {
            return Ok(false);
        };
        let Some(current) = stored.certificate() else {
            return Ok(false);
        };
        if current.expires_at() != warned.expires_at || current.last_warned_days() != previous {
            return Ok(false);
        }
        stored.warn_certificate(threshold);
        drop(profiles);
        self.events.lock().unwrap().push(event.clone());
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }
}
