use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FarmingPlantingDirectory {
    pool: PgPool,
}

impl FarmingPlantingDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl finance::PlantingDirectory for FarmingPlantingDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<finance::PlantingInfo>, UseCaseError> {
        Ok(farming::find_plantings(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|planting| finance::PlantingInfo {
                id: planting.id,
                field_name: planting.field_name,
                harvest_id: planting.harvest_id,
                removed: planting.removed,
            })
            .collect())
    }

    async fn machines(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<finance::MachineInfo>, UseCaseError> {
        Ok(farming::find_machines(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|machine| finance::MachineInfo {
                id: machine.id,
                name: machine.name,
                active: machine.active,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use finance::PlantingDirectory;

    use super::*;

    #[sqlx::test]
    async fn finance_gets_the_companys_plantings_removed_ones_included(pool: PgPool) {
        farming::migrate(&pool).await.unwrap();
        let (company_id, field, kept, removed, harvest_id) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        sqlx::query(
            "INSERT INTO farming.fields (id, company_id, name, area_m2, created_at)
             VALUES ($1, $2, 'Talhão A', 10000, now())",
        )
        .bind(field)
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        for (id, deleted) in [(kept, false), (removed, true)] {
            sqlx::query(
                "INSERT INTO farming.plantings
                   (id, company_id, field_id, harvest_id, planted_area_m2, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, 10000, now(), CASE WHEN $5 THEN now() END)",
            )
            .bind(id)
            .bind(company_id)
            .bind(field)
            .bind(harvest_id)
            .bind(deleted)
            .execute(&pool)
            .await
            .unwrap();
        }
        let directory = FarmingPlantingDirectory::new(pool);

        let mut found = directory.find(company_id, &[kept, removed]).await.unwrap();
        found.sort_by_key(|planting| planting.id);
        let elsewhere = directory.find(Uuid::now_v7(), &[kept]).await.unwrap();

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, kept);
        assert_eq!(found[0].field_name, "Talhão A");
        assert_eq!(found[0].harvest_id, harvest_id);
        assert!(!found[0].removed);
        assert!(found[1].removed);
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test]
    async fn finance_gets_the_companys_machines_inactive_ones_included(pool: PgPool) {
        farming::migrate(&pool).await.unwrap();
        let (company_id, tractor, truck) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        for (id, name, active) in [(tractor, "Trator azul", true), (truck, "Caminhão", false)] {
            sqlx::query(
                "INSERT INTO farming.machines (id, company_id, name, kind, active, created_at)
                 VALUES ($1, $2, $3, 'other', $4, now())",
            )
            .bind(id)
            .bind(company_id)
            .bind(name)
            .bind(active)
            .execute(&pool)
            .await
            .unwrap();
        }
        let directory = FarmingPlantingDirectory::new(pool);

        let mut found = directory
            .machines(company_id, &[tractor, truck])
            .await
            .unwrap();
        found.sort_by_key(|machine| machine.id);
        let elsewhere = directory
            .machines(Uuid::now_v7(), &[tractor])
            .await
            .unwrap();

        assert_eq!(
            found,
            [
                finance::MachineInfo {
                    id: tractor,
                    name: "Trator azul".to_string(),
                    active: true,
                },
                finance::MachineInfo {
                    id: truck,
                    name: "Caminhão".to_string(),
                    active: false,
                },
            ]
        );
        assert!(elsewhere.is_empty());
    }
}
