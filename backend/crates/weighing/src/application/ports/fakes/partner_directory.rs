use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;

#[derive(Default)]
pub struct FakePartnerDirectory {
    partners: HashMap<(Uuid, Uuid), String>,
}

impl FakePartnerDirectory {
    pub fn with(mut self, company_id: Uuid, partner_id: Uuid, name: &str) -> Self {
        self.partners
            .insert((company_id, partner_id), name.to_string());
        self
    }
}

#[async_trait]
impl PartnerDirectory for FakePartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.partners.contains_key(&(company_id, partner_id)))
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(ids
            .iter()
            .filter_map(|id| {
                self.partners
                    .get(&(company_id, *id))
                    .map(|name| (*id, name.clone()))
            })
            .collect())
    }

    async fn search_ids(
        &self,
        company_id: Uuid,
        term: &str,
        limit: u32,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let term = term.to_lowercase();
        let mut found: Vec<(String, Uuid)> = self
            .partners
            .iter()
            .filter(|((company, _), name)| {
                *company == company_id && name.to_lowercase().contains(&term)
            })
            .map(|((_, id), name)| (name.to_lowercase(), *id))
            .collect();
        found.sort();
        Ok(found
            .into_iter()
            .take(limit as usize)
            .map(|(_, id)| id)
            .collect())
    }
}
