use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::value_objects::TicketStockKind;
use shared_kernel::{RepositoryError, UseCaseError};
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

    async fn harvest_at(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<Option<Option<Uuid>>, UseCaseError> {
        Ok(inventory::find_entry_harvest_at(&self.pool, company_id, product_id, at).await?)
    }

    /// The balances `inventory`'s `PostTicketStockUseCase` would take from or add to: an exit left
    /// to the stock may be split over the grain sem safra and every harvest started by its date.
    async fn balances(
        &self,
        company_id: Uuid,
        loads: &[weighing::TicketLoad],
    ) -> Result<HashMap<Uuid, i64>, UseCaseError> {
        let tickets: Vec<Uuid> = loads.iter().map(|load| load.ticket_id).collect();
        let products: Vec<Uuid> = loads.iter().map(|load| load.product_id).collect();
        let owners: Vec<Option<Uuid>> = loads.iter().map(|load| load.owner_id).collect();
        let harvests: Vec<Option<Uuid>> = loads.iter().map(|load| load.harvest_id).collect();
        let without_harvest: Vec<bool> = loads.iter().map(|load| load.without_harvest).collect();
        let exits: Vec<bool> = loads
            .iter()
            .map(|load| load.kind == TicketStockKind::Exit)
            .collect();
        let moments: Vec<DateTime<Utc>> = loads.iter().map(|load| load.occurred_at).collect();
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT l.ticket_id, COALESCE(sum(b.quantity), 0)::bigint
             FROM UNNEST($2::uuid[], $3::uuid[], $4::uuid[], $5::uuid[], $6::boolean[],
                         $7::boolean[], $8::timestamptz[])
               AS l (ticket_id, product_id, owner_id, harvest_id, without_harvest, leaves,
                     occurred_at)
             CROSS JOIN LATERAL (
               SELECT (least(l.occurred_at, now()) AT TIME ZONE 'America/Sao_Paulo')::date AS day
             ) w
             JOIN inventory.products p
               ON p.company_id = $1 AND p.id = l.product_id AND p.deleted_at IS NULL
              AND p.unit = 'kilogram'
             LEFT JOIN inventory.stock_balances b
               ON b.company_id = $1 AND b.product_id = l.product_id
              AND b.owner_id IS NOT DISTINCT FROM l.owner_id
              AND CASE
                    WHEN p.category <> 'grain' THEN b.harvest_id IS NULL
                    WHEN l.harvest_id IS NOT NULL THEN b.harvest_id = l.harvest_id
                    WHEN l.without_harvest THEN b.harvest_id IS NULL
                    WHEN l.leaves THEN b.harvest_id IS NULL OR b.harvest_id IN (
                      SELECT h.id FROM inventory.harvests h
                      WHERE h.company_id = $1 AND h.crop = p.subcategory
                        AND h.deleted_at IS NULL AND h.starts_on <= w.day)
                    ELSE b.harvest_id IS NOT DISTINCT FROM (
                      SELECT h.id FROM inventory.harvests h
                      WHERE h.company_id = $1 AND h.crop = p.subcategory
                        AND h.deleted_at IS NULL AND w.day BETWEEN h.starts_on AND h.ends_on
                      ORDER BY h.starts_on DESC, h.id DESC LIMIT 1)
                  END
             GROUP BY l.ticket_id",
        )
        .bind(company_id)
        .bind(&tickets)
        .bind(&products)
        .bind(&owners)
        .bind(&harvests)
        .bind(&without_harvest)
        .bind(&exits)
        .bind(&moments)
        .fetch_all(&self.pool)
        .await
        .map_err(RepositoryError::from)?;
        Ok(rows.into_iter().collect())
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
    use chrono::TimeZone;

    use super::*;
    use crate::adapters::testing::{harvest_of, product_of};

    fn at(year: i32, month: u32, day: u32, hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(year, month, day, hour, 0, 0).unwrap()
    }

    #[sqlx::test]
    async fn weighing_gets_the_harvest_that_holds_the_weighing_date_in_brasilia(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let soy = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        harvest_of(&pool, company_id, "Milho 2025/26", "corn").await;
        let soybean = product_of(
            &pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        let catalog = InventoryHarvestCatalog::new(pool);

        let inside =
            weighing::HarvestCatalog::harvest_at(&catalog, company_id, soybean, at(2026, 5, 1, 2))
                .await
                .unwrap();
        let outside =
            weighing::HarvestCatalog::harvest_at(&catalog, company_id, soybean, at(2026, 5, 1, 4))
                .await
                .unwrap();

        assert_eq!(inside, Some(Some(soy)));
        assert_eq!(outside, Some(None));
    }

    #[sqlx::test]
    async fn weighing_gets_sem_safra_for_a_product_that_is_not_grain(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        let diesel = product_of(&pool, company_id, "Diesel", "other", None, "kilogram").await;
        let catalog = InventoryHarvestCatalog::new(pool);

        let harvest =
            weighing::HarvestCatalog::harvest_at(&catalog, company_id, diesel, at(2026, 1, 10, 12))
                .await
                .unwrap();

        assert_eq!(harvest, Some(None));
    }

    #[sqlx::test]
    async fn weighing_cannot_tell_the_harvest_of_a_product_of_another_company(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let other_company = Uuid::now_v7();
        let soybean = product_of(
            &pool,
            other_company,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        let catalog = InventoryHarvestCatalog::new(pool);

        let harvest = weighing::HarvestCatalog::harvest_at(
            &catalog,
            Uuid::now_v7(),
            soybean,
            at(2026, 1, 10, 12),
        )
        .await
        .unwrap();

        assert_eq!(harvest, None);
    }

    async fn hold(
        pool: &PgPool,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) {
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, $4, $5, 0)",
        )
        .bind(company_id)
        .bind(product_id)
        .bind(owner_id)
        .bind(harvest_id)
        .bind(quantity)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test]
    async fn weighing_gets_the_balance_where_each_ticket_would_be_posted(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let old = harvest_of(&pool, company_id, "Soja 2025/26", "soybean").await;
        let new: Uuid = sqlx::query_scalar(
            "INSERT INTO inventory.harvests
               (id, company_id, name, crop, starts_on, ends_on, created_at)
             VALUES ($1, $2, 'Soja 2026/27', 'soybean', '2026-05-01', '2026-11-30', now())
             RETURNING id",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        let soybean = product_of(
            &pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        let residue = product_of(&pool, company_id, "Quirera", "other", None, "kilogram").await;
        let bags = product_of(&pool, company_id, "Sacaria", "other", None, "unit").await;
        let magno = Uuid::now_v7();
        hold(&pool, company_id, soybean, None, None, 1).await;
        hold(&pool, company_id, soybean, None, Some(old), 20).await;
        hold(&pool, company_id, soybean, None, Some(new), 300).await;
        hold(&pool, company_id, soybean, Some(magno), Some(old), 4_000).await;
        hold(&pool, company_id, residue, None, None, 50_000).await;
        hold(&pool, company_id, bags, None, None, 600_000).await;
        let catalog = InventoryHarvestCatalog::new(pool);
        let load = |kind, occurred_at| weighing::TicketLoad {
            ticket_id: Uuid::now_v7(),
            kind,
            product_id: soybean,
            owner_id: None,
            harvest_id: None,
            without_harvest: false,
            occurred_at,
        };
        let (january, may) = (at(2026, 1, 10, 12), at(2026, 5, 10, 12));
        let exit = |occurred_at| load(TicketStockKind::Exit, occurred_at);
        let entry = |occurred_at| load(TicketStockKind::Entry, occurred_at);
        let expected = [
            (exit(january), Some(21)),
            (exit(may), Some(321)),
            (exit(at(2025, 1, 10, 12)), Some(1)),
            (entry(january), Some(20)),
            (entry(may), Some(300)),
            (entry(at(2025, 1, 10, 12)), Some(1)),
            (
                weighing::TicketLoad {
                    harvest_id: Some(new),
                    ..exit(january)
                },
                Some(300),
            ),
            (
                weighing::TicketLoad {
                    without_harvest: true,
                    ..exit(may)
                },
                Some(1),
            ),
            (
                weighing::TicketLoad {
                    owner_id: Some(magno),
                    ..exit(may)
                },
                Some(4_000),
            ),
            (
                weighing::TicketLoad {
                    owner_id: Some(Uuid::now_v7()),
                    ..exit(may)
                },
                Some(0),
            ),
            (
                weighing::TicketLoad {
                    product_id: residue,
                    ..exit(may)
                },
                Some(50_000),
            ),
            (
                weighing::TicketLoad {
                    product_id: bags,
                    ..exit(may)
                },
                None,
            ),
        ];
        let loads: Vec<_> = expected.iter().map(|(load, _)| load.clone()).collect();

        let balances = weighing::HarvestCatalog::balances(&catalog, company_id, &loads)
            .await
            .unwrap();
        let elsewhere = weighing::HarvestCatalog::balances(&catalog, Uuid::now_v7(), &loads)
            .await
            .unwrap();

        for (load, balance) in &expected {
            assert_eq!(balances.get(&load.ticket_id), balance.as_ref(), "{load:?}");
        }
        assert!(elsewhere.is_empty());
    }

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
