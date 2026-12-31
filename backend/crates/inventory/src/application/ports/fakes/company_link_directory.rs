use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::company_link_directory::{CompanyLinkDirectory, CompanyLinkSummary};

#[derive(Default)]
pub struct FakeCompanyLinkDirectory {
    links: HashMap<Uuid, Vec<CompanyLinkSummary>>,
    other_document: HashSet<Uuid>,
    compared: Mutex<Vec<Uuid>>,
}

impl FakeCompanyLinkDirectory {
    pub fn with(mut self, farm_company_id: Uuid, link: CompanyLinkSummary) -> Self {
        self.links.entry(farm_company_id).or_default().push(link);
        self
    }

    pub fn with_another_document(mut self, partner_id: Uuid) -> Self {
        self.other_document.insert(partner_id);
        self
    }

    pub fn compared(&self) -> Vec<Uuid> {
        self.compared.lock().unwrap().clone()
    }
}

#[async_trait]
impl CompanyLinkDirectory for FakeCompanyLinkDirectory {
    async fn links_of_farm(
        &self,
        farm_company_id: Uuid,
    ) -> Result<Vec<CompanyLinkSummary>, UseCaseError> {
        Ok(self
            .links
            .get(&farm_company_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn partner_is_the_farm(
        &self,
        _farm_company_id: Uuid,
        link: &CompanyLinkSummary,
    ) -> Result<bool, UseCaseError> {
        self.compared.lock().unwrap().push(link.partner_id);
        Ok(!self.other_document.contains(&link.partner_id))
    }
}
