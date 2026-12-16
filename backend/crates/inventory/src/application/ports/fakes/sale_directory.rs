use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::sale_directory::SaleDirectory;

#[derive(Default)]
pub struct FakeSaleDirectory {
    titles: HashMap<(Uuid, Uuid), Uuid>,
}

impl FakeSaleDirectory {
    pub fn with(mut self, company_id: Uuid, movement_id: Uuid, title_id: Uuid) -> Self {
        self.titles.insert((company_id, movement_id), title_id);
        self
    }
}

#[async_trait]
impl SaleDirectory for FakeSaleDirectory {
    async fn titles_by_movement(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, UseCaseError> {
        Ok(movement_ids
            .iter()
            .filter_map(|id| {
                self.titles
                    .get(&(company_id, *id))
                    .map(|title| (*id, *title))
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn finds_the_title_of_each_movement_of_the_company_only() {
        let (company_id, movement_id, other_movement, title_id) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let sales = FakeSaleDirectory::default().with(company_id, movement_id, title_id);

        let found = sales
            .titles_by_movement(company_id, &[movement_id, other_movement])
            .await
            .unwrap();
        let other_company = sales
            .titles_by_movement(Uuid::now_v7(), &[movement_id])
            .await
            .unwrap();

        assert_eq!(found, HashMap::from([(movement_id, title_id)]));
        assert!(other_company.is_empty());
    }
}
