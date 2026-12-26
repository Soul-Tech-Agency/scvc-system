use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{CONTENTION, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::company_logo_repository::{
    CompanyLogoRepository, LogoSet, MakeAction,
};
use crate::enterprise::entities::company_logo::CompanyLogo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogoFailure {
    BeforeTheCommit,
    AfterTheCommit,
    Contention,
    Unknown,
}

#[derive(Default)]
pub struct FakeCompanyLogoRepository {
    pub logos: Mutex<Vec<CompanyLogo>>,
    pub removed_companies: Mutex<Vec<Uuid>>,
    pub actions: Mutex<Vec<ActionPerformed>>,
    pub failure: Mutex<Option<LogoFailure>>,
}

fn lost() -> RepositoryError {
    RepositoryError::Unexpected("connection lost".into())
}

impl FakeCompanyLogoRepository {
    pub fn with(logos: Vec<CompanyLogo>) -> Self {
        Self {
            logos: Mutex::new(logos),
            ..Self::default()
        }
    }

    fn is_removed(&self, company_id: Uuid) -> bool {
        self.removed_companies.lock().unwrap().contains(&company_id)
    }

    fn of(&self, company_id: Uuid) -> Option<CompanyLogo> {
        let logos = self.logos.lock().unwrap();
        logos
            .iter()
            .find(|logo| logo.company_id == company_id)
            .cloned()
    }

    fn before_the_commit(&self) -> Result<(), RepositoryError> {
        match *self.failure.lock().unwrap() {
            Some(LogoFailure::BeforeTheCommit | LogoFailure::Unknown) => Err(lost()),
            Some(LogoFailure::Contention) => Err(RepositoryError::Conflict(CONTENTION.to_string())),
            Some(LogoFailure::AfterTheCommit) | None => Ok(()),
        }
    }

    fn write(
        &self,
        company_id: Uuid,
        logo: Option<&CompanyLogo>,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut logos = self.logos.lock().unwrap();
        logos.retain(|kept| kept.company_id != company_id);
        logos.extend(logo.cloned());
        self.actions.lock().unwrap().push(action);
        if self.failure.lock().unwrap().is_some() {
            return Err(lost());
        }
        Ok(())
    }
}

#[async_trait]
impl CompanyLogoRepository for FakeCompanyLogoRepository {
    async fn find(&self, company_id: Uuid) -> Result<Option<CompanyLogo>, RepositoryError> {
        Ok(self.of(company_id).filter(|_| !self.is_removed(company_id)))
    }

    async fn find_many(&self, company_ids: &[Uuid]) -> Result<Vec<CompanyLogo>, RepositoryError> {
        Ok(company_ids.iter().filter_map(|id| self.of(*id)).collect())
    }

    async fn company_is_active(&self, company_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(!self.is_removed(company_id))
    }

    async fn is_saved(&self, company_id: Uuid, file_id: Uuid) -> Result<bool, RepositoryError> {
        match *self.failure.lock().unwrap() {
            Some(LogoFailure::Unknown) => Err(lost()),
            Some(LogoFailure::Contention) => panic!("a refused lock needs no second look"),
            _ => Ok(self
                .of(company_id)
                .is_some_and(|logo| logo.file_id == file_id)),
        }
    }

    async fn set(
        &self,
        logo: &CompanyLogo,
        action: MakeAction<'_>,
    ) -> Result<LogoSet, RepositoryError> {
        self.before_the_commit()?;
        if self.is_removed(logo.company_id) {
            return Ok(LogoSet::NoCompany);
        }
        let current = self.of(logo.company_id);
        if let Some(same) = current.as_ref().filter(|kept| kept.sha256 == logo.sha256) {
            return Ok(LogoSet::Same(same.clone()));
        }
        self.write(logo.company_id, Some(logo), action(current.as_ref()))?;
        Ok(LogoSet::Saved(current))
    }

    async fn remove(
        &self,
        company_id: Uuid,
        action: MakeAction<'_>,
    ) -> Result<Option<CompanyLogo>, RepositoryError> {
        let current = self.of(company_id);
        let action = action(current.as_ref());
        self.before_the_commit()?;
        if current.is_some() {
            self.write(company_id, None, action)?;
        }
        Ok(current)
    }
}
