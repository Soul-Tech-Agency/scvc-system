use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct InventoryHarvestCatalog {
    pool: PgPool,
}

impl InventoryHarvestCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn to_finance(harvest: inventory::HarvestSummary) -> (Uuid, String) {
    (harvest.id, harvest.crop)
}

#[async_trait]
impl weighing::HarvestCatalog for InventoryHarvestCatalog {
    async fn exists(&self, company_id: Uuid, harvest_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(
            !inventory::find_harvests(&self.pool, company_id, &[harvest_id])
                .await?
                .is_empty(),
        )
    }
}

#[async_trait]
impl finance::HarvestCatalog for InventoryHarvestCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(inventory::find_harvests(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(to_finance)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    #[test]
    fn finance_gets_the_harvest_crop_not_its_name() {
        let id = Uuid::now_v7();
        let harvest = inventory::HarvestSummary {
            id,
            name: "Soja 2025/26".into(),
            crop: "soybean".into(),
            starts_on: NaiveDate::from_ymd_opt(2025, 9, 1).unwrap(),
            ends_on: NaiveDate::from_ymd_opt(2026, 8, 31).unwrap(),
        };

        assert_eq!(to_finance(harvest), (id, "soybean".to_string()));
    }
}
