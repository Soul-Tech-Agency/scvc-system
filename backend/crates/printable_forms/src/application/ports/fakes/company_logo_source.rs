use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::company_logo_source::{CompanyLogoSource, FoundLogo, ImageFile};

#[derive(Debug, Default)]
pub struct FakeCompanyLogoSource {
    logos: Mutex<HashMap<Uuid, FoundLogo>>,
}

impl FakeCompanyLogoSource {
    pub fn set(&self, company_id: Uuid, logo: FoundLogo) {
        self.logos.lock().unwrap().insert(company_id, logo);
    }
}

#[async_trait]
impl CompanyLogoSource for FakeCompanyLogoSource {
    async fn current(&self, company_id: Uuid, _file: ImageFile) -> Result<FoundLogo, UseCaseError> {
        let logos = self.logos.lock().unwrap();
        Ok(logos.get(&company_id).cloned().unwrap_or(FoundLogo::None))
    }
}
