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
