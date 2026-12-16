use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::shareholder_directory::ShareholderDirectory;

#[derive(Default)]
pub struct FakeShareholderDirectory {
    shareholders: HashSet<(Uuid, Uuid)>,
}

impl FakeShareholderDirectory {
    pub fn with(mut self, company_id: Uuid, partner_id: Uuid) -> Self {
        self.shareholders.insert((company_id, partner_id));
        self
    }
}

#[async_trait]
impl ShareholderDirectory for FakeShareholderDirectory {
    async fn shareholder_ids(&self, company_id: Uuid) -> Result<HashSet<Uuid>, UseCaseError> {
        Ok(self
            .shareholders
            .iter()
            .filter(|(company, _)| *company == company_id)
            .map(|(_, partner)| *partner)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lists_the_shareholders_of_the_company_only() {
        let (company_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let shareholders = FakeShareholderDirectory::default().with(company_id, partner_id);

        let found = shareholders.shareholder_ids(company_id).await.unwrap();
        let other_company = shareholders.shareholder_ids(Uuid::now_v7()).await.unwrap();

        assert_eq!(found, HashSet::from([partner_id]));
        assert!(other_company.is_empty());
    }
}
