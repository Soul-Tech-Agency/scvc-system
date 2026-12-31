use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::PartnerType;
use uuid::Uuid;

use crate::application::ports::partner_directory::{DirectoryPartner, PartnerDirectory};

#[derive(Default, Clone)]
pub struct FakePartnerDirectory {
    partners: HashMap<(Uuid, Uuid), DirectoryPartner>,
}

impl FakePartnerDirectory {
    pub fn with(
        mut self,
        company_id: Uuid,
        partner_id: Uuid,
        name: &str,
        document: &str,
        types: &[PartnerType],
    ) -> Self {
        self.partners.insert(
            (company_id, partner_id),
            DirectoryPartner {
                name: name.to_string(),
                document: Some(document.to_string()),
                types: types.to_vec(),
            },
        );
        self
    }

    pub fn without_document(
        mut self,
        company_id: Uuid,
        partner_id: Uuid,
        name: &str,
        types: &[PartnerType],
    ) -> Self {
        self.partners.insert(
            (company_id, partner_id),
            DirectoryPartner {
                name: name.to_string(),
                document: None,
                types: types.to_vec(),
            },
        );
        self
    }
}

#[async_trait]
impl PartnerDirectory for FakePartnerDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectoryPartner>, UseCaseError> {
        Ok(ids
            .iter()
            .filter_map(|id| {
                self.partners
                    .get(&(company_id, *id))
                    .map(|partner| (*id, partner.clone()))
            })
            .collect())
    }
}
