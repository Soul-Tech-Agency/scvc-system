use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::{corrupt, refuse_conflict};
use crate::application::repositories::{
    HarvestCost, HarvestFilter, HarvestRepository, Outcome, Refusal,
};
use crate::enterprise::entities::Harvest;
use crate::enterprise::value_objects::Crop;

#[derive(FromRow)]
struct HarvestRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    crop: String,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl HarvestRow {
    fn into_harvest(self) -> Result<Harvest, RepositoryError> {
        let crop = Crop::parse(&self.crop).ok_or_else(|| {
            corrupt(shared_kernel::DomainError::invalid(
                "crop",
                "Cultura inválida.",
            ))
        })?;
        Harvest::restore(
            self.id,
            self.company_id,
            &self.name,
            crop,
            self.starts_on,
            self.ends_on,
            self.created_at,
            self.deleted_at,
        )
        .map_err(corrupt)
    }
}

#[derive(FromRow)]
struct CostRow {
    product_id: Uuid,
    quantity: i64,
    cost: i64,
}

const FIND: &str = "
SELECT id, company_id, name, crop, starts_on, ends_on, created_at, deleted_at
FROM inventory.harvests
WHERE company_id = $1 AND id = $2 AND ($3 OR deleted_at IS NULL)";

const FIND_CONTAINING: &str = "
SELECT id, company_id, name, crop, starts_on, ends_on, created_at, deleted_at
FROM inventory.harvests
WHERE company_id = $1 AND crop = $2 AND starts_on <= $3 AND ends_on >= $3 AND deleted_at IS NULL
ORDER BY starts_on DESC, id DESC
LIMIT 1";

const EXISTS_NAME: &str = "
SELECT EXISTS (
  SELECT 1 FROM inventory.harvests
  WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL AND ($3::UUID IS NULL OR id <> $3)
)";

macro_rules! harvest_filter {
    () => {
        "
FROM inventory.harvests
WHERE company_id = $1
  AND ($4::UUID[] IS NULL OR id = ANY($4))
  AND (deleted_at IS NULL OR $4::UUID[] IS NOT NULL)
  AND ($2::TEXT IS NULL OR crop = $2)
  AND ($3::DATE IS NULL OR (starts_on <= $3 AND ends_on >= $3))"
    };
}

const LIST: &str = concat!(
    "SELECT id, company_id, name, crop, starts_on, ends_on, created_at, deleted_at",
    harvest_filter!(),
    " ORDER BY starts_on DESC, id DESC LIMIT $5 OFFSET $6"
);

const COUNT: &str = concat!("SELECT count(*)", harvest_filter!());

const OVERLAP_LOCK: &str = "SELECT pg_advisory_xact_lock(hashtextextended('inventory.harvest:' || $1::TEXT || ':' || $2, 0))";

const OVERLAPS: &str = "
SELECT EXISTS (
  SELECT 1 FROM inventory.harvests
  WHERE company_id = $1 AND crop = $2 AND deleted_at IS NULL AND id <> $3
    AND starts_on <= $5 AND ends_on >= $4
)";

const INSERT: &str = "
INSERT INTO inventory.harvests (id, company_id, name, crop, starts_on, ends_on, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";

const UPDATE: &str = "
UPDATE inventory.harvests SET name = $3, starts_on = $4, ends_on = $5, deleted_at = $6
WHERE id = $1 AND company_id = $2";

const LOCK: &str = "SELECT id FROM inventory.harvests WHERE id = $1 AND company_id = $2 FOR UPDATE";

const HAS_STOCK: &str = "SELECT EXISTS (SELECT 1 FROM inventory.stock_balances WHERE company_id = $2 AND harvest_id = $1 AND quantity <> 0)";

const IN_USE: &str = "
SELECT EXISTS (SELECT 1 FROM inventory.movement_lines WHERE company_id = $2 AND harvest_id = $1)
    OR EXISTS (SELECT 1 FROM inventory.movements WHERE company_id = $2 AND used_in_harvest_id = $1)";

const DELETE_BALANCES: &str =
    "DELETE FROM inventory.stock_balances WHERE company_id = $2 AND harvest_id = $1";

const DELETE: &str = "DELETE FROM inventory.harvests WHERE id = $1 AND company_id = $2";

const COSTS: &str = "
WITH used AS (
  SELECT id FROM inventory.movements
  WHERE company_id = $1 AND used_in_harvest_id = $2 AND kind IN ('exit', 'loss')
)
SELECT l.product_id, (-SUM(l.quantity))::BIGINT AS quantity, (-SUM(l.cost))::BIGINT AS cost
FROM inventory.movement_lines l
JOIN inventory.movements m ON m.id = l.movement_id
WHERE m.company_id = $1
  AND (m.id IN (SELECT id FROM used) OR (m.origin = 'reversal' AND m.origin_id IN (SELECT id FROM used)))
GROUP BY l.product_id
ORDER BY l.product_id";

pub(crate) struct PgHarvestRepository {
    pool: PgPool,
}

async fn overlaps(conn: &mut PgConnection, harvest: &Harvest) -> Result<bool, RepositoryError> {
    sqlx::query(OVERLAP_LOCK)
        .bind(harvest.company_id())
        .bind(harvest.crop().as_str())
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_scalar(OVERLAPS)
        .bind(harvest.company_id())
        .bind(harvest.crop().as_str())
        .bind(harvest.id())
        .bind(harvest.starts_on())
        .bind(harvest.ends_on())
        .fetch_one(&mut *conn)
        .await?)
}

async fn lock(conn: &mut PgConnection, harvest: &Harvest) -> Result<(), RepositoryError> {
    sqlx::query(LOCK)
        .bind(harvest.id())
        .bind(harvest.company_id())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn write_update(conn: &mut PgConnection, harvest: &Harvest) -> Result<(), RepositoryError> {
    sqlx::query(UPDATE)
        .bind(harvest.id())
        .bind(harvest.company_id())
        .bind(harvest.name())
        .bind(harvest.starts_on())
        .bind(harvest.ends_on())
        .bind(harvest.deleted_at())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn exists(
    conn: &mut PgConnection,
    query: &'static str,
    harvest: &Harvest,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(query)
        .bind(harvest.id())
        .bind(harvest.company_id())
        .fetch_one(&mut *conn)
        .await?)
}

fn name_in_use(error: RepositoryError) -> Result<Outcome<()>, RepositoryError> {
    refuse_conflict(
        error,
        "harvests_company_name_key",
        Refusal::HarvestNameInUse,
    )
}

impl PgHarvestRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
        include_removed: bool,
    ) -> Result<Option<Harvest>, RepositoryError> {
        sqlx::query_as::<_, HarvestRow>(FIND)
            .bind(company_id)
            .bind(id)
            .bind(include_removed)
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
        self.find(company_id, id, false).await
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError> {
        self.find(company_id, id, true).await
    }

    async fn find_containing(
        &self,
        company_id: Uuid,
        crop: Crop,
        date: NaiveDate,
    ) -> Result<Option<Harvest>, RepositoryError> {
        sqlx::query_as::<_, HarvestRow>(FIND_CONTAINING)
            .bind(company_id)
            .bind(crop.as_str())
            .bind(date)
            .fetch_optional(&self.pool)
            .await?
            .map(HarvestRow::into_harvest)
            .transpose()
    }

    async fn exists_name(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(EXISTS_NAME)
            .bind(company_id)
            .bind(name)
            .bind(except)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestFilter,
        page: &PageRequest,
    ) -> Result<Page<Harvest>, RepositoryError> {
        let crop = filter.crop.map(|c| c.as_str());
        let rows = sqlx::query_as::<_, HarvestRow>(LIST)
            .bind(company_id)
            .bind(crop)
            .bind(filter.date)
            .bind(filter.ids.as_deref())
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .bind(company_id)
            .bind(crop)
            .bind(filter.date)
            .bind(filter.ids.as_deref())
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(HarvestRow::into_harvest)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn register(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if overlaps(&mut tx, harvest).await? {
            return Ok(Outcome::Refused(Refusal::HarvestOverlap));
        }
        let written = sqlx::query(INSERT)
            .bind(harvest.id())
            .bind(harvest.company_id())
            .bind(harvest.name())
            .bind(harvest.crop().as_str())
            .bind(harvest.starts_on())
            .bind(harvest.ends_on())
            .bind(harvest.created_at())
            .bind(harvest.deleted_at())
            .execute(&mut *tx)
            .await;
        if let Err(error) = written {
            return name_in_use(error.into());
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn update(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if overlaps(&mut tx, harvest).await? {
            return Ok(Outcome::Refused(Refusal::HarvestOverlap));
        }
        if let Err(error) = write_update(&mut tx, harvest).await {
            return name_in_use(error);
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, harvest).await?;
        if exists(&mut tx, HAS_STOCK, harvest).await? {
            return Ok(Outcome::Refused(Refusal::HarvestHasStock));
        }
        write_update(&mut tx, harvest).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, harvest).await?;
        if exists(&mut tx, IN_USE, harvest).await? {
            return Ok(Outcome::Refused(Refusal::HarvestInUse));
        }
        sqlx::query(DELETE_BALANCES)
            .bind(harvest.id())
            .bind(harvest.company_id())
            .execute(&mut *tx)
            .await?;
        sqlx::query(DELETE)
            .bind(harvest.id())
            .bind(harvest.company_id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn costs(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<HarvestCost>, RepositoryError> {
        let rows = sqlx::query_as::<_, CostRow>(COSTS)
            .bind(company_id)
            .bind(harvest_id)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(|r| HarvestCost {
                product_id: r.product_id,
                quantity: r.quantity,
                cost: r.cost,
            })
            .collect())
    }
}
