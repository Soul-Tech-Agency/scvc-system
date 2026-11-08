use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::{corrupt, like_pattern};
use crate::application::repositories::traits::sector_repository::{SectorFilter, SectorRepository};
use crate::enterprise::entities::sector::{Sector, SectorRecord};
use crate::enterprise::value_objects::person_ref::PersonRef;

macro_rules! sector_select {
    () => {
        "SELECT s.id, s.company_id, s.area_id, s.name, s.what_to_look_at, s.frequency_days,
                s.version, s.created_at, s.deleted_at,
                ARRAY(SELECT c.user_id FROM tasks.sector_caretakers c
                      WHERE c.sector_id = s.id ORDER BY c.position) AS caretaker_user_ids,
                ARRAY(SELECT c.partner_id FROM tasks.sector_caretakers c
                      WHERE c.sector_id = s.id ORDER BY c.position) AS caretaker_partner_ids
         FROM tasks.sectors s "
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct SectorRow {
    id: Uuid,
    company_id: Uuid,
    area_id: Uuid,
    name: String,
    what_to_look_at: Option<String>,
    frequency_days: i32,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    caretaker_user_ids: Vec<Option<Uuid>>,
    caretaker_partner_ids: Vec<Option<Uuid>>,
}

impl SectorRow {
    fn into_sector(self) -> Result<Sector, RepositoryError> {
        let caretakers = self
            .caretaker_user_ids
            .into_iter()
            .zip(self.caretaker_partner_ids)
            .map(|(user_id, partner_id)| PersonRef::restore(user_id, partner_id))
            .collect::<Result<Vec<_>, _>>()
            .map_err(corrupt)?;
        Sector::restore(SectorRecord {
            id: self.id,
            company_id: self.company_id,
            area_id: self.area_id,
            name: self.name,
            caretakers,
            what_to_look_at: self.what_to_look_at,
            frequency_days: self.frequency_days,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

fn sectors(rows: Vec<SectorRow>) -> Result<Vec<Sector>, RepositoryError> {
    rows.into_iter().map(SectorRow::into_sector).collect()
}

pub struct PgSectorRepository {
    pool: PgPool,
}

impl PgSectorRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SectorRepository for PgSectorRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Sector>, RepositoryError> {
        let row: Option<SectorRow> = sqlx::query_as(concat!(
            sector_select!(),
            "WHERE s.company_id = $1 AND s.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(SectorRow::into_sector).transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Sector>, RepositoryError> {
        let rows: Vec<SectorRow> = sqlx::query_as(concat!(
            sector_select!(),
            "WHERE s.company_id = $1 AND s.id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        sectors(rows)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SectorFilter,
        page: &PageRequest,
    ) -> Result<Page<Sector>, RepositoryError> {
        let search = filter.search.as_deref().map(like_pattern);
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM tasks.sectors s
             WHERE s.company_id = $1
               AND ($2::uuid IS NULL OR s.area_id = $2)
               AND ($3::text IS NULL OR s.name ILIKE $3)
               AND ($4 OR s.deleted_at IS NULL)",
        )
        .bind(company_id)
        .bind(filter.area_id)
        .bind(search.as_deref())
        .bind(filter.include_removed)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<SectorRow> = sqlx::query_as(concat!(
            sector_select!(),
            "JOIN tasks.areas a ON a.id = s.area_id
             WHERE s.company_id = $1
               AND ($2::uuid IS NULL OR s.area_id = $2)
               AND ($3::text IS NULL OR s.name ILIKE $3)
               AND ($4 OR s.deleted_at IS NULL)
             ORDER BY lower(a.name), lower(s.name), s.id
             LIMIT $5 OFFSET $6"
        ))
        .bind(company_id)
        .bind(filter.area_id)
        .bind(search.as_deref())
        .bind(filter.include_removed)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: sectors(rows)?,
            total,
        })
    }

    async fn active(&self, company_id: Uuid) -> Result<Vec<Sector>, RepositoryError> {
        let rows: Vec<SectorRow> = sqlx::query_as(concat!(
            sector_select!(),
            "WHERE s.company_id = $1 AND s.deleted_at IS NULL"
        ))
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        sectors(rows)
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        let taken = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM tasks.sectors
               WHERE company_id = $1 AND deleted_at IS NULL AND lower(name) = lower($2)
                 AND ($3::uuid IS NULL OR id <> $3)
             )",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?;
        Ok(taken)
    }

    async fn has_active_in_area(
        &self,
        company_id: Uuid,
        area_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        let found = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM tasks.sectors
               WHERE company_id = $1 AND area_id = $2 AND deleted_at IS NULL
             )",
        )
        .bind(company_id)
        .bind(area_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(found)
    }
}
