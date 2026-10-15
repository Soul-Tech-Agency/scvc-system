use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::partner_directory::{PartnerDirectory, PartnerInfo};

#[derive(Default)]
pub struct FakePartnerDirectory {
    partners: Vec<(Uuid, PartnerInfo)>,
}

impl FakePartnerDirectory {
    pub fn with(mut self, company_id: Uuid, partner: PartnerInfo) -> Self {
        self.partners.push((company_id, partner));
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
}
