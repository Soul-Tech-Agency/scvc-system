use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{corrupt, write_error};
use crate::application::repositories::traits::harvest_repository::{
    HarvestFilter, HarvestRepository,
};
use crate::enterprise::entities::harvest::{Harvest, HarvestRecord};
use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::harvest_season::HarvestSeason;

macro_rules! select_harvests {
    () => {
        "SELECT id, company_id, name, crop, season, starts_on, ends_on, created_at, deleted_at
         FROM inventory.harvests"
    };
}

macro_rules! filter_harvests {
    () => {
        " WHERE company_id = $1 AND deleted_at IS NULL
            AND ($2::text IS NULL OR crop = $2)
            AND ($3::date IS NULL OR $3 BETWEEN starts_on AND ends_on)"
    };
}

#[derive(sqlx::FromRow)]
struct HarvestRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    crop: String,
    season: Option<String>,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl HarvestRow {
    fn into_harvest(self) -> Result<Harvest, RepositoryError> {
        Harvest::restore(HarvestRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            crop: self.crop.parse::<Crop>().map_err(corrupt)?,
            season: self
                .season
                .as_deref()
                .map(str::parse::<HarvestSeason>)
                .transpose()
                .map_err(corrupt)?,
            starts_on: self.starts_on,
            ends_on: self.ends_on,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgHarvestRepository {
    pool: PgPool,
}

async fn lock_crop(conn: &mut PgConnection, harvest: &Harvest) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "inventory.harvests:{}:{}",
            harvest.company_id(),
            harvest.crop().as_str()
        ))
        .execute(&mut *conn)
        .await?;
    Ok(())
}

impl PgHarvestRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn fetch(
        &self,
        query: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError> {
        sqlx::query_as::<_, HarvestRow>(query)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(HarvestRow::into_harvest)
            .transpose()
    }
}

#[async_trait]
impl HarvestRepository for PgHarvestRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError> {
        self.fetch(
            concat!(
                select_harvests!(),
                " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError> {
        self.fetch(
            concat!(select_harvests!(), " WHERE company_id = $1 AND id = $2"),
            company_id,
            id,
        )
        .await
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Harvest>, RepositoryError> {
        sqlx::query_as::<_, HarvestRow>(concat!(
            select_harvests!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(HarvestRow::into_harvest)
        .collect()
    }

    async fn of_crop(&self, company_id: Uuid, crop: Crop) -> Result<Vec<Harvest>, RepositoryError> {
        sqlx::query_as::<_, HarvestRow>(concat!(
            select_harvests!(),
            " WHERE company_id = $1 AND crop = $2 AND deleted_at IS NULL
              ORDER BY starts_on DESC, id DESC"
        ))
        .bind(company_id)
        .bind(crop.as_str())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(HarvestRow::into_harvest)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestFilter,
        page: &PageRequest,
    ) -> Result<Page<Harvest>, RepositoryError> {
        let crop = filter.crop.map(|crop| crop.as_str());
        let items = sqlx::query_as::<_, HarvestRow>(concat!(
            select_harvests!(),
            filter_harvests!(),
            " ORDER BY starts_on DESC, id DESC LIMIT $4 OFFSET $5"
        ))
        .bind(company_id)
        .bind(crop)
        .bind(filter.date)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(HarvestRow::into_harvest)
        .collect::<Result<_, _>>()?;

        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM inventory.harvests",
            filter_harvests!()
        ))
        .bind(company_id)
        .bind(crop)
        .bind(filter.date)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM inventory.harvests
               WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn has_stock(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM inventory.stock_balances
               WHERE company_id = $1 AND harvest_id = $2 AND quantity <> 0)",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn in_use(&self, _company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM inventory.movement_lines WHERE harvest_id = $1)
                 OR EXISTS (SELECT 1 FROM inventory.movements WHERE used_in_harvest_id = $1)",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_crop(&mut tx, harvest).await?;
        sqlx::query(
            "INSERT INTO inventory.harvests
               (id, company_id, name, crop, season, starts_on, ends_on, created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(harvest.id())
        .bind(harvest.company_id())
        .bind(harvest.name())
        .bind(harvest.crop().as_str())
        .bind(harvest.season().map(|season| season.as_str()))
        .bind(harvest.starts_on())
        .bind(harvest.ends_on())
        .bind(harvest.created_at())
        .bind(harvest.deleted_at())
        .execute(&mut *tx)
        .await
        .map_err(write_error)?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_crop(&mut tx, harvest).await?;
        let stored: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT deleted_at FROM inventory.harvests
             WHERE id = $1 AND company_id = $2
             FOR UPDATE",
        )
        .bind(harvest.id())
        .bind(harvest.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(stored) = stored else {
            return Err(RepositoryError::Conflict("inventory.harvests".to_string()));
        };
        if stored.is_none() && harvest.deleted_at().is_some() {
            let has_stock: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                   SELECT 1 FROM inventory.stock_balances
                   WHERE company_id = $1 AND harvest_id = $2 AND quantity <> 0)",
            )
            .bind(harvest.company_id())
            .bind(harvest.id())
            .fetch_one(&mut *tx)
            .await?;
            if has_stock {
                return Err(RepositoryError::Conflict(
                    "inventory.stock_balances".to_string(),
                ));
            }
        }
        let updated = sqlx::query(
            "UPDATE inventory.harvests
             SET name = $3, starts_on = $4, ends_on = $5, deleted_at = $6, season = $7
             WHERE id = $1 AND company_id = $2",
        )
        .bind(harvest.id())
        .bind(harvest.company_id())
        .bind(harvest.name())
        .bind(harvest.starts_on())
        .bind(harvest.ends_on())
        .bind(harvest.deleted_at())
        .bind(harvest.season().map(|season| season.as_str()))
        .execute(&mut *tx)
        .await
        .map_err(write_error)?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Conflict("inventory.harvests".to_string()));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM inventory.harvests
             WHERE id = $1 AND company_id = $2
             FOR UPDATE",
        )
        .bind(harvest.id())
        .bind(harvest.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            return Err(RepositoryError::Conflict("inventory.harvests".to_string()));
        }
        let in_use: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM inventory.movement_lines WHERE harvest_id = $1)
                 OR EXISTS (SELECT 1 FROM inventory.movements WHERE used_in_harvest_id = $1)",
        )
        .bind(harvest.id())
        .fetch_one(&mut *tx)
        .await?;
        if in_use {
            return Err(RepositoryError::Conflict("inventory.movements".to_string()));
        }
        let deleted = sqlx::query(
            "DELETE FROM inventory.harvests
             WHERE id = $1 AND company_id = $2",
        )
        .bind(harvest.id())
        .bind(harvest.company_id())
        .execute(&mut *tx)
        .await?;
        if deleted.rows_affected() != 1 {
            return Err(RepositoryError::Conflict("inventory.harvests".to_string()));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{date, harvest, soybean_harvest};
    use crate::infra::database::testing::{action, migrate};

    #[sqlx::test(migrations = false)]
    async fn the_type_is_stored_and_only_harvests_of_the_same_type_may_not_overlap(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgHarvestRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let corn = |name: &str, season: Option<HarvestSeason>, starts_on: &str, ends_on: &str| {
            let mut harvest = harvest(company_id, name, Crop::Corn, starts_on, ends_on);
            harvest.change_season(season);
            harvest
        };
        let summer = corn(
            "Milho verão 2025/26",
            Some(HarvestSeason::First),
            "2025-09-01",
            "2026-07-31",
        );
        let second = corn(
            "Milho safrinha 2026",
            Some(HarvestSeason::Second),
            "2026-01-01",
            "2026-08-31",
        );
        let untyped = corn("Milho 2026", None, "2026-02-01", "2026-06-30");
        let crossing = corn(
            "Milho safrinha tardio",
            Some(HarvestSeason::Second),
            "2026-08-01",
            "2026-12-31",
        );
        for harvest in [&summer, &second, &untyped] {
            repository
                .register(harvest, &action(harvest.id()))
                .await
                .unwrap();
        }

        assert!(matches!(
            repository.register(&crossing, &action(crossing.id())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "harvests_no_overlap_per_season"
        ));
        assert_eq!(
            repository
                .find_by_id(company_id, second.id())
                .await
                .unwrap()
                .unwrap()
                .season(),
            Some(HarvestSeason::Second)
        );
        let mut cleared = second.clone();
        cleared.change_season(None);
        assert!(matches!(
            repository.save(&cleared, &action(cleared.id())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "harvests_no_overlap_per_season"
        ));
        let mut retyped = untyped.clone();
        retyped.change_season(Some(HarvestSeason::Third));
        repository
            .save(&retyped, &action(retyped.id()))
            .await
            .unwrap();
        assert_eq!(
            repository
                .find_by_id(company_id, untyped.id())
                .await
                .unwrap()
                .unwrap()
                .season(),
            Some(HarvestSeason::Third)
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_overlap_that_slips_past_the_usecase_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgHarvestRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let first = soybean_harvest(company_id);
        repository
            .register(&first, &action(first.id()))
            .await
            .unwrap();
        let crossing = harvest(
            company_id,
            "Soja safrinha",
            Crop::Soybean,
            "2026-04-30",
            "2026-07-31",
        );
        let corn = harvest(
            company_id,
            "Milho 2026",
            Crop::Corn,
            "2026-01-01",
            "2026-07-31",
        );

        assert!(matches!(
            repository.register(&crossing, &action(crossing.id())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "harvests_no_overlap_per_season"
        ));
        repository
            .register(&corn, &action(corn.id()))
            .await
            .unwrap();

        let mut removed = first.clone();
        removed.remove();
        repository
            .save(&removed, &action(removed.id()))
            .await
            .unwrap();
        repository
            .register(&crossing, &action(crossing.id()))
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn lists_latest_start_first_by_crop_and_by_a_date_in_the_period(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgHarvestRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let old = harvest(
            company_id,
            "Soja 2024/25",
            Crop::Soybean,
            "2024-09-01",
            "2025-04-30",
        );
        let current = soybean_harvest(company_id);
        let corn = harvest(
            company_id,
            "Milho 2026",
            Crop::Corn,
            "2026-01-01",
            "2026-07-31",
        );
        for harvest in [&old, &current, &corn] {
            repository
                .register(harvest, &action(harvest.id()))
                .await
                .unwrap();
        }
        let page = PageRequest::new(None, None).unwrap();
        let names = |page: Page<Harvest>| {
            page.items
                .iter()
                .map(|harvest| harvest.name().to_string())
                .collect::<Vec<_>>()
        };

        let all = repository
            .list(company_id, &HarvestFilter::default(), &page)
            .await
            .unwrap();
        let soybean = repository
            .list(
                company_id,
                &HarvestFilter {
                    crop: Some(Crop::Soybean),
                    date: None,
                },
                &page,
            )
            .await
            .unwrap();
        let on = repository
            .list(
                company_id,
                &HarvestFilter {
                    crop: None,
                    date: Some(date("2026-04-30")),
                },
                &page,
            )
            .await
            .unwrap();

        assert_eq!(names(all), ["Milho 2026", "Soja 2025/26", "Soja 2024/25"]);
        assert_eq!(names(soybean), ["Soja 2025/26", "Soja 2024/25"]);
        assert_eq!(names(on), ["Milho 2026", "Soja 2025/26"]);
        assert_eq!(
            repository
                .of_crop(company_id, Crop::Soybean)
                .await
                .unwrap()
                .iter()
                .map(Harvest::id)
                .collect::<Vec<_>>(),
            [current.id(), old.id()]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn purge_deletes_a_harvest_nothing_used(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgHarvestRepository::new(pool.clone());
        let harvest = soybean_harvest(Uuid::now_v7());
        repository
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();

        assert!(
            !repository
                .in_use(harvest.company_id(), harvest.id())
                .await
                .unwrap()
        );
        assert!(
            !repository
                .has_stock(harvest.company_id(), harvest.id())
                .await
                .unwrap()
        );
        repository
            .purge(&harvest, &action(harvest.id()))
            .await
            .unwrap();

        assert!(
            repository
                .find_any(harvest.company_id(), harvest.id())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn overlapping_harvests_registered_at_once_leave_one_and_conflict_the_others(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = std::sync::Arc::new(PgHarvestRepository::new(pool.clone()));

        for round in 0..5 {
            let company_id = Uuid::now_v7();
            let tasks: Vec<_> = (0..6)
                .map(|index| {
                    let repository = repository.clone();
                    let rival = harvest(
                        company_id,
                        &format!("Soja {round}/{index}"),
                        Crop::Soybean,
                        "2025-09-01",
                        "2026-04-30",
                    );
                    tokio::spawn(
                        async move { repository.register(&rival, &action(rival.id())).await },
                    )
                })
                .collect();
            let mut registered = 0;
            for task in tasks {
                match task.await.unwrap() {
                    Ok(()) => registered += 1,
                    Err(RepositoryError::Conflict(_)) => {}
                    other => panic!("expected a conflict, got {other:?}"),
                }
            }

            assert_eq!(registered, 1);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn overlapping_period_changes_at_once_leave_one_and_conflict_the_others(pool: PgPool) {
        migrate(&pool).await;
        let repository = std::sync::Arc::new(PgHarvestRepository::new(pool.clone()));

        for round in 0..5 {
            let company_id = Uuid::now_v7();
            let mut rivals = Vec::new();
            for index in 0..6 {
                let rival = harvest(
                    company_id,
                    &format!("Soja {round}/{index}"),
                    Crop::Soybean,
                    &format!("20{}-01-01", 10 + index),
                    &format!("20{}-02-01", 10 + index),
                );
                repository
                    .register(&rival, &action(rival.id()))
                    .await
                    .unwrap();
                rivals.push(rival);
            }
            let tasks: Vec<_> = rivals
                .into_iter()
                .map(|mut rival| {
                    let repository = repository.clone();
                    rival
                        .change_period(date("2025-09-01"), date("2026-04-30"))
                        .unwrap();
                    tokio::spawn(async move { repository.save(&rival, &action(rival.id())).await })
                })
                .collect();
            let mut saved = 0;
            for task in tasks {
                match task.await.unwrap() {
                    Ok(()) => saved += 1,
                    Err(RepositoryError::Conflict(_)) => {}
                    other => panic!("expected a conflict, got {other:?}"),
                }
            }

            assert_eq!(saved, 1);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_deadlock_while_writing_a_harvest_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgHarvestRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let soy = harvest(
            company_id,
            "Soja",
            Crop::Soybean,
            "2025-09-01",
            "2026-04-30",
        );
        let corn = harvest(company_id, "Milho", Crop::Corn, "2026-01-01", "2026-07-31");
        for stored in [&soy, &corn] {
            repository
                .register(stored, &action(stored.id()))
                .await
                .unwrap();
        }
        let touch = "UPDATE inventory.harvests SET name = name WHERE id = $1";
        let (first, second) = (soy.id(), corn.id());
        let mut one = pool.begin().await.unwrap();
        let mut other = pool.begin().await.unwrap();
        sqlx::query(touch)
            .bind(first)
            .execute(&mut *one)
            .await
            .unwrap();
        sqlx::query(touch)
            .bind(second)
            .execute(&mut *other)
            .await
            .unwrap();
        let crossing = tokio::spawn(async move {
            let result = sqlx::query(touch).bind(second).execute(&mut *one).await;
            drop(one);
            result.map(|_| ())
        });

        let here = sqlx::query(touch)
            .bind(first)
            .execute(&mut *other)
            .await
            .map(|_| ());
        drop(other);
        let there = crossing.await.unwrap();

        let mut deadlocks: Vec<sqlx::Error> =
            [here, there].into_iter().filter_map(Result::err).collect();
        assert_eq!(deadlocks.len(), 1);
        let deadlock = deadlocks.remove(0);
        assert_eq!(
            deadlock
                .as_database_error()
                .and_then(|database| database.code())
                .as_deref(),
            Some("40P01")
        );
        assert!(matches!(
            write_error(deadlock),
            RepositoryError::Conflict(_)
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn harvests_with_the_same_name_registered_at_once_leave_one(pool: PgPool) {
        migrate(&pool).await;
        let repository = std::sync::Arc::new(PgHarvestRepository::new(pool.clone()));
        let company_id = Uuid::now_v7();

        let tasks: Vec<_> = (0..6)
            .map(|index| {
                let repository = repository.clone();
                let rival = harvest(
                    company_id,
                    "Soja 2025/26",
                    Crop::Soybean,
                    &format!("20{}-01-01", 10 + index),
                    &format!("20{}-02-01", 10 + index),
                );
                tokio::spawn(async move { repository.register(&rival, &action(rival.id())).await })
            })
            .collect();
        let mut registered = 0;
        for task in tasks {
            match task.await.unwrap() {
                Ok(()) => registered += 1,
                Err(RepositoryError::Conflict(_)) => {}
                other => panic!("expected a conflict, got {other:?}"),
            }
        }

        assert_eq!(registered, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn removing_a_harvest_that_holds_stock_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgHarvestRepository::new(pool.clone());
        let mut harvest = soybean_harvest(Uuid::now_v7());
        repository
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, 10, 0)",
        )
        .bind(harvest.company_id())
        .bind(Uuid::now_v7())
        .bind(harvest.id())
        .execute(&pool)
        .await
        .unwrap();
        harvest.remove();

        assert!(matches!(
            repository.save(&harvest, &action(harvest.id())).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            repository
                .find_by_id(harvest.company_id(), harvest.id())
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_harvest_with_only_zero_balances_can_be_removed_and_one_that_is_gone_conflicts(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgHarvestRepository::new(pool.clone());
        let mut harvest = soybean_harvest(Uuid::now_v7());
        repository
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, 0, 0)",
        )
        .bind(harvest.company_id())
        .bind(Uuid::now_v7())
        .bind(harvest.id())
        .execute(&pool)
        .await
        .unwrap();
        let never_stored = soybean_harvest(Uuid::now_v7());
        let mut never_stored_removed = never_stored.clone();
        never_stored_removed.remove();
        harvest.remove();

        repository
            .save(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        repository
            .save(&harvest, &action(harvest.id()))
            .await
            .unwrap();

        assert!(
            repository
                .find_by_id(harvest.company_id(), harvest.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            repository
                .save(&never_stored_removed, &action(never_stored.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
    }
}
