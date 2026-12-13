use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::repositories::traits::company_logo_repository::CompanyLogoRepository;
use crate::enterprise::entities::company_logo::CompanyLogo;

#[derive(Default)]
pub struct FakeCompanyLogoRepository {
    logos: Mutex<Vec<CompanyLogo>>,
}

impl FakeCompanyLogoRepository {
    pub fn with(logos: Vec<CompanyLogo>) -> Self {
        Self {
            logos: Mutex::new(logos),
        }
    }
}

#[async_trait]
impl CompanyLogoRepository for FakeCompanyLogoRepository {
    async fn find_many(&self, company_ids: &[Uuid]) -> Result<Vec<CompanyLogo>, RepositoryError> {
        Ok(self
            .logos
            .lock()
            .unwrap()
            .iter()
            .filter(|logo| company_ids.contains(&logo.company_id()))
            .cloned()
            .collect())
    }
}
