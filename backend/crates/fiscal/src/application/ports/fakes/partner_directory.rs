use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use shared_kernel::value_objects::Document;

use crate::application::ports::partner_directory::{PartnerDirectory, PartnerInfo, PartnerRef};

#[derive(Default)]
pub struct FakePartnerDirectory {
    partners: Vec<(Uuid, PartnerInfo)>,
    refs: Vec<(Uuid, PartnerRef)>,
}

impl FakePartnerDirectory {
    pub fn with(mut self, company_id: Uuid, partner: PartnerInfo) -> Self {
        self.partners.push((company_id, partner));
        self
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
