use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::value_objects::{CompanyKind, TicketStockKind};
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::PartyCompanyDirectory;

pub struct InventoryHarvestCatalog {
    pool: PgPool,
}

#[derive(sqlx::FromRow)]
struct LoadBalanceRow {
    ticket_id: Uuid,
    category: String,
    quantity: i64,
    harvest_ids: Vec<Option<Uuid>>,
    harvest_names: Vec<Option<String>>,
}

impl LoadBalanceRow {
    fn into_balance(
        self,
        load: &weighing::TicketLoad,
        company: Option<CompanyKind>,
    ) -> weighing::LoadBalance {
        let grain = self.category == "grain";
        let refusing = inventory::application_required_in(
            load.kind,
            &self.category,
            load.owner_id,
            load.counterparty_id,
        );
        let harvests = self.harvest_ids.into_iter().zip(self.harvest_names);
        weighing::LoadBalance {
            quantity_grams: self.quantity,
            may_go_negative: if grain {
                inventory::grain_ticket_may_go_negative(load.owner_id)
            } else {
                load.owner_id.is_some()
            },
            application_required: refusing.is_some() && refusing == company,
            harvests: harvests
                .filter(|_| grain)
                .map(|(id, name)| {
                    Some(weighing::HarvestRef {
                        id: id?,
                        name: name?,
                    })
                })
                .collect(),
        }
    }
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

    /// The balances `inventory`'s `PostTicketStockUseCase` would take from or add to, whether it lets
    /// them go below zero, and whether it only lets the load out by a field application: an exit left
    /// to the stock may be split over the grain sem safra and every harvest started by its date.
    async fn balances(
        &self,
        company_id: Uuid,
        loads: &[weighing::TicketLoad],
    ) -> Result<HashMap<Uuid, weighing::LoadBalance>, UseCaseError> {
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
        let rows: Vec<LoadBalanceRow> = sqlx::query_as(
            "SELECT l.ticket_id, p.category,
                    COALESCE(sum(b.quantity), 0)::bigint AS quantity,
                    array_agg(place.id ORDER BY place.starts_on NULLS FIRST, place.id)
                      AS harvest_ids,
                    array_agg(place.name ORDER BY place.starts_on NULLS FIRST, place.id)
                      AS harvest_names
             FROM UNNEST($2::uuid[], $3::uuid[], $4::uuid[], $5::uuid[], $6::boolean[],
                         $7::boolean[], $8::timestamptz[])
               AS l (ticket_id, product_id, owner_id, harvest_id, without_harvest, leaves,
                     occurred_at)
             JOIN inventory.products p
               ON p.company_id = $1 AND p.id = l.product_id AND p.deleted_at IS NULL
              AND p.unit = 'kilogram'
             CROSS JOIN LATERAL (
               SELECT p.category = 'grain' AS grain,
                      (least(l.occurred_at, now()) AT TIME ZONE 'America/Sao_Paulo')::date AS day
             ) w
             CROSS JOIN LATERAL (
               SELECT CASE
                        WHEN NOT w.grain THEN NULL
                        WHEN l.harvest_id IS NOT NULL THEN l.harvest_id
                        WHEN l.without_harvest OR l.leaves THEN NULL
                        ELSE (
                          SELECT h.id FROM inventory.harvests h
                          WHERE h.company_id = $1 AND h.crop = p.subcategory
                            AND h.deleted_at IS NULL AND w.day BETWEEN h.starts_on AND h.ends_on
                          ORDER BY h.starts_on DESC, h.id DESC LIMIT 1)
                      END AS harvest_id
             ) c
             CROSS JOIN LATERAL (
               SELECT NULL::uuid AS id, NULL::text AS name, NULL::date AS starts_on
               WHERE c.harvest_id IS NULL
               UNION ALL
               SELECT h.id, h.name, h.starts_on FROM inventory.harvests h
               WHERE h.company_id = $1 AND h.crop = p.subcategory AND h.deleted_at IS NULL
                 AND CASE
                       WHEN c.harvest_id IS NOT NULL THEN h.id = c.harvest_id
                       ELSE w.grain AND l.leaves AND NOT l.without_harvest
                         AND h.starts_on <= w.day
                     END
             ) place
             LEFT JOIN inventory.stock_balances b
               ON b.company_id = $1 AND b.product_id = l.product_id
              AND b.owner_id IS NOT DISTINCT FROM l.owner_id
              AND b.harvest_id IS NOT DISTINCT FROM place.id
             GROUP BY l.ticket_id, p.category",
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
        let companies = PartyCompanyDirectory::new(self.pool.clone());
        let company = inventory::CompanyDirectory::kind(&companies, company_id).await?;
        let loads: HashMap<Uuid, &weighing::TicketLoad> =
            loads.iter().map(|load| (load.ticket_id, load)).collect();
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let load = loads.get(&row.ticket_id)?;
                Some((row.ticket_id, row.into_balance(load, company)))
            })
            .collect())
    }

    async fn moved(
        &self,
        company_id: Uuid,
        movement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, weighing::MovedStock>, UseCaseError> {
        Ok(
            inventory::find_moved_balances(&self.pool, company_id, movement_ids)
                .await?
                .into_iter()
                .map(|(movement_id, balance)| {
                    let moved = weighing::MovedStock {
                        product_id: balance.product_id,
                        owner_id: balance.owner_id,
                    };
                    (movement_id, moved)
                })
                .collect(),
        )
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
        party::migrate(&pool).await.unwrap();
        inventory::migrate(&pool).await.unwrap();
        let company_id: Uuid = sqlx::query_scalar(
            "INSERT INTO party.companies (id, name, document, kind, version, created_at)
             VALUES ($1, 'Fazenda Boa Vista', '11222333000181', 'farm', 1, now())
             RETURNING id",
        )
        .bind(Uuid::now_v7())
        .fetch_one(&pool)
        .await
        .unwrap();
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
        let corn = harvest_of(&pool, company_id, "Milho 2025/26", "corn").await;
        let residue = product_of(&pool, company_id, "Quirera", "other", None, "kilogram").await;
        let bags = product_of(&pool, company_id, "Sacaria", "other", None, "unit").await;
        let urea = product_of(
            &pool,
            company_id,
            "Ureia",
            "fertilizer",
            Some("urea"),
            "kilogram",
        )
        .await;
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
            counterparty_id: None,
            harvest_id: None,
            without_harvest: false,
            occurred_at,
        };
        let (january, may) = (at(2026, 1, 10, 12), at(2026, 5, 10, 12));
        let exit = |occurred_at| load(TicketStockKind::Exit, occurred_at);
        let entry = |occurred_at| load(TicketStockKind::Entry, occurred_at);
        let (first, second) = (Some("Soja 2025/26"), Some("Soja 2026/27"));
        let expected = [
            (exit(january), Some((21, vec![None, first]))),
            (exit(may), Some((321, vec![None, first, second]))),
            (exit(at(2025, 1, 10, 12)), Some((1, vec![None]))),
            (entry(january), Some((20, vec![first]))),
            (entry(may), Some((300, vec![second]))),
            (entry(at(2025, 1, 10, 12)), Some((1, vec![None]))),
            (
                weighing::TicketLoad {
                    harvest_id: Some(new),
                    ..exit(january)
                },
                Some((300, vec![second])),
            ),
            (
                weighing::TicketLoad {
                    harvest_id: Some(corn),
                    ..exit(may)
                },
                None,
            ),
            (
                weighing::TicketLoad {
                    without_harvest: true,
                    ..exit(may)
                },
                Some((1, vec![None])),
            ),
            (
                weighing::TicketLoad {
                    owner_id: Some(magno),
                    ..exit(may)
                },
                Some((4_000, vec![None, first, second])),
            ),
            (
                weighing::TicketLoad {
                    owner_id: Some(Uuid::now_v7()),
                    ..exit(may)
                },
                Some((0, vec![None, first, second])),
            ),
            (
                weighing::TicketLoad {
                    product_id: residue,
                    harvest_id: Some(old),
                    ..exit(may)
                },
                Some((50_000, Vec::new())),
            ),
            (
                weighing::TicketLoad {
                    product_id: residue,
                    owner_id: Some(magno),
                    ..exit(may)
                },
                Some((0, Vec::new())),
            ),
            (
                weighing::TicketLoad {
                    product_id: bags,
                    ..exit(may)
                },
                None,
            ),
            (
                weighing::TicketLoad {
                    product_id: urea,
                    ..exit(may)
                },
                Some((0, Vec::new())),
            ),
            (
                weighing::TicketLoad {
                    product_id: urea,
                    counterparty_id: Some(magno),
                    ..exit(may)
                },
                Some((0, Vec::new())),
            ),
        ];
        let loads: Vec<_> = expected.iter().map(|(load, _)| load.clone()).collect();

        let balances = weighing::HarvestCatalog::balances(&catalog, company_id, &loads)
            .await
            .unwrap();
        let elsewhere = weighing::HarvestCatalog::balances(&catalog, Uuid::now_v7(), &loads)
            .await
            .unwrap();

        for (load, expected) in &expected {
            let balance = balances.get(&load.ticket_id);
            let found = balance.map(|balance| {
                let names = balance.harvests.iter();
                let names = names.map(|harvest| Some(harvest.as_ref()?.name.as_str()));
                (balance.quantity_grams, names.collect::<Vec<_>>())
            });
            assert_eq!(&found, expected, "{load:?}");
            let grain = load.product_id == soybean;
            assert!(
                balance.is_none_or(|balance| balance.may_go_negative
                    == (load.owner_id.is_some()
                        || grain && inventory::grain_ticket_may_go_negative(None))),
                "{load:?}"
            );
            let applied = load.product_id == urea && load.counterparty_id.is_none();
            assert!(
                balance.is_none_or(|balance| balance.application_required == applied),
                "{load:?}"
            );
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
