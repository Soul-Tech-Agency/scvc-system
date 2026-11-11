use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use shared_kernel::value_objects::Document;

use crate::application::ports::partner_directory::{PartnerDirectory, PartnerInfo, PartnerRef};

#[derive(Default)]
pub struct FakePartnerDirectory {
    partners: Mutex<Vec<(Uuid, PartnerInfo)>>,
    refs: Vec<(Uuid, PartnerRef)>,
}

impl FakePartnerDirectory {
    pub fn with(mut self, company_id: Uuid, partner: PartnerInfo) -> Self {
        self.partners
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((company_id, partner));
        self
    }

    /// Replaces the partner with the same id, as an edit in `party` would.
    pub fn replace(&self, company_id: Uuid, partner: PartnerInfo) {
        let mut partners = self
            .partners
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        partners.retain(|(company, stored)| !(*company == company_id && stored.id == partner.id));
        partners.push((company_id, partner));
    }

    pub fn with_ref(mut self, company_id: Uuid, partner: PartnerRef) -> Self {
        self.refs.push((company_id, partner));
        self
    }
}

#[async_trait]
impl PartnerDirectory for FakePartnerDirectory {
    async fn details(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PartnerInfo>, UseCaseError> {
        Ok(self
            .partners
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .filter(|(company, partner)| *company == company_id && ids.contains(&partner.id))
            .map(|(_, partner)| partner.clone())
            .collect())
    }

    async fn by_documents(
        &self,
        company_id: Uuid,
        documents: &[Document],
    ) -> Result<Vec<PartnerRef>, UseCaseError> {
        Ok(self
            .refs
            .iter()
            .filter(|(company, partner)| {
                *company == company_id && documents.contains(&partner.document)
            })
            .map(|(_, partner)| partner.clone())
            .collect())
    }
}
