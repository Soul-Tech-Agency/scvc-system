use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use shared_kernel::value_objects::Document;

use crate::application::ports::partner_directory::{
    PartnerDirectory, PartnerDocument, PartnerInfo, PartnerRef,
};

#[derive(Default)]
pub struct FakePartnerDirectory {
    partners: Mutex<Vec<(Uuid, PartnerInfo)>>,
    documents: Mutex<Vec<PartnerDocument>>,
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

    /// The documents of a partner who has or had several. The others have the one of their
    /// `PartnerInfo`.
    pub fn set_documents(&self, partner_id: Uuid, documents: Vec<PartnerDocument>) {
        let mut stored = self
            .documents
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        stored.retain(|document| document.partner_id != partner_id);
        stored.extend(documents);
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

    async fn documents(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
    ) -> Result<Vec<PartnerDocument>, UseCaseError> {
        let partners = self.details(company_id, partner_ids).await?;
        let stored = self
            .documents
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Ok(partners
            .into_iter()
            .flat_map(|partner| {
                let several: Vec<PartnerDocument> = stored
                    .iter()
                    .filter(|document| document.partner_id == partner.id)
                    .cloned()
                    .collect();
                let single = partner
                    .document
                    .filter(|_| several.is_empty())
                    .map(|document| PartnerDocument {
                        id: partner.id,
                        partner_id: partner.id,
                        unit_name: None,
                        document,
                        state_registration: partner.state_registration,
                        address: partner.address,
                        removed: false,
                    });
                several.into_iter().chain(single)
            })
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
