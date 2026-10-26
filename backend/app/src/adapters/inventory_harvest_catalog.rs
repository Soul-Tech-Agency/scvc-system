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

#[async_trait]
impl weighing::HarvestCatalog for InventoryHarvestCatalog {
    async fn exists(&self, company_id: Uuid, harvest_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(
            !inventory::find_harvests(&self.pool, company_id, &[harvest_id])
                .await?
                .is_empty(),
        )
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(inventory::find_harvests(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|harvest| (harvest.id, harvest.name))
            .collect())
    }
}

#[async_trait]
impl finance::HarvestCatalog for InventoryHarvestCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<finance::HarvestInfo>, UseCaseError> {
        Ok(inventory::find_harvests(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|harvest| finance::HarvestInfo {
                id: harvest.id,
                name: harvest.name,
                crop: harvest.crop,
                starts_on: harvest.starts_on,
                ends_on: harvest.ends_on,
            })
            .collect())
    }
}

#[async_trait]
impl farming::HarvestCatalog for InventoryHarvestCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<farming::CatalogHarvest>, UseCaseError> {
        Ok(inventory::find_harvests(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|harvest| farming::CatalogHarvest {
                id: harvest.id,
                name: harvest.name,
                crop: harvest.crop,
                season: harvest.season,
                starts_on: harvest.starts_on,
                ends_on: harvest.ends_on,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::harvest_of;

    #[sqlx::test]
    async fn weighing_checks_and_names_the_harvests_of_the_company(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let soy = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        let catalog = InventoryHarvestCatalog::new(pool);

        assert!(
            weighing::HarvestCatalog::exists(&catalog, company_id, soy)
                .await
                .unwrap()
        );
        assert!(
            !weighing::HarvestCatalog::exists(&catalog, Uuid::now_v7(), soy)
                .await
                .unwrap()
        );
        let names = weighing::HarvestCatalog::names(&catalog, company_id, &[soy, Uuid::now_v7()])
            .await
            .unwrap();
        assert_eq!(names.len(), 1);
        assert_eq!(names[&soy], "Soja 2025/26");
    }

    #[sqlx::test]
    async fn finance_gets_the_name_and_crop_of_the_harvests_not_removed(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let soy = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        let removed = harvest_of(&pool, company_id, "Milho 2025", "corn").await;
        sqlx::query("UPDATE inventory.harvests SET deleted_at = now() WHERE id = $1")
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        let catalog = InventoryHarvestCatalog::new(pool);

        let harvests = finance::HarvestCatalog::find(&catalog, company_id, &[soy, removed])
            .await
            .unwrap();
        assert!(
            finance::HarvestCatalog::find(&catalog, Uuid::now_v7(), &[soy])
                .await
                .unwrap()
                .is_empty()
        );

        assert_eq!(
            harvests,
            [finance::HarvestInfo {
                id: soy,
                name: "Soja 2025/26".to_string(),
                crop: "soybean".to_string(),
                starts_on: chrono::NaiveDate::from_ymd_opt(2025, 9, 1).unwrap(),
                ends_on: chrono::NaiveDate::from_ymd_opt(2026, 4, 30).unwrap(),
            }]
        );
    }

    #[sqlx::test]
    async fn farming_gets_the_harvests_of_the_company_not_removed_with_their_season(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let corn = harvest_of(&pool, company_id, "Milho safrinha 2026", "corn").await;
        let removed = harvest_of(&pool, company_id, "Soja 2024/25", "soybean").await;
        let other = harvest_of(&pool, Uuid::now_v7(), "Soja alheia", "soybean").await;
        sqlx::query(
            "UPDATE inventory.harvests
             SET season = CASE WHEN id = $1 THEN 'second' ELSE season END,
                 deleted_at = CASE WHEN id = $2 THEN now() ELSE deleted_at END
             WHERE id IN ($1, $2)",
        )
        .bind(corn)
        .bind(removed)
        .execute(&pool)
        .await
        .unwrap();
        let catalog = InventoryHarvestCatalog::new(pool);

        let harvests = farming::HarvestCatalog::find(&catalog, company_id, &[corn, removed, other])
            .await
            .unwrap();

        assert_eq!(
            harvests,
            [farming::CatalogHarvest {
                id: corn,
                name: "Milho safrinha 2026".to_string(),
                crop: "corn".to_string(),
                season: Some("second".to_string()),
                starts_on: chrono::NaiveDate::from_ymd_opt(2025, 9, 1).unwrap(),
                ends_on: chrono::NaiveDate::from_ymd_opt(2026, 4, 30).unwrap(),
            }]
        );
    }
}
