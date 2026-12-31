use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::task_repository::split;
use super::{corrupt, people};
use crate::application::repositories::traits::routine_repository::{
    RoutineFilter, RoutineRepository,
};
use crate::enterprise::entities::routine::{ChecklistItem, Routine, RoutineRecord};
use crate::enterprise::value_objects::recurrence::Recurrence;

macro_rules! routine_select {
    () => {
        "SELECT r.id, r.company_id, r.title, r.area_id, r.sector_id, r.recurrence, r.every_days,
                r.weekdays, r.start_date, r.applies_from, r.version, r.created_at, r.deleted_at,
                ARRAY(SELECT p.user_id FROM tasks.routine_responsibles p
                      WHERE p.routine_id = r.id ORDER BY p.position) AS responsible_user_ids,
                ARRAY(SELECT p.partner_id FROM tasks.routine_responsibles p
                      WHERE p.routine_id = r.id ORDER BY p.position) AS responsible_partner_ids,
                ARRAY(SELECT i.id FROM tasks.routine_items i
                      WHERE i.routine_id = r.id ORDER BY i.position) AS item_ids,
                ARRAY(SELECT i.text FROM tasks.routine_items i
                      WHERE i.routine_id = r.id ORDER BY i.position) AS item_texts
         FROM tasks.routines r "
    };
}

macro_rules! routine_filter {
    () => {
        "WHERE r.company_id = $1
           AND ($2::uuid IS NULL OR r.area_id = $2)
           AND ($3::uuid IS NULL OR r.sector_id = $3)
           AND ($4::uuid[] IS NULL OR EXISTS (
                 SELECT 1 FROM tasks.routine_responsibles p
                 WHERE p.routine_id = r.id
                   AND (p.user_id = ANY($4) OR p.partner_id = ANY($5))))
           AND ($6 OR r.deleted_at IS NULL) "
    };
}

#[derive(sqlx::FromRow)]
struct RoutineRow {
    id: Uuid,
    company_id: Uuid,
    title: String,
    area_id: Uuid,
    sector_id: Option<Uuid>,
    recurrence: String,
    every_days: Option<i32>,
    weekdays: Option<Vec<i16>>,
    start_date: NaiveDate,
    applies_from: NaiveDate,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    responsible_user_ids: Vec<Option<Uuid>>,
    responsible_partner_ids: Vec<Option<Uuid>>,
    item_ids: Vec<Uuid>,
    item_texts: Vec<String>,
}

impl RoutineRow {
    fn into_routine(self) -> Result<Routine, RepositoryError> {
        let weekdays: Vec<i32> = self
            .weekdays
            .unwrap_or_default()
            .into_iter()
            .map(i32::from)
            .collect();
        let kind = self.recurrence.parse().map_err(corrupt)?;
        Routine::restore(RoutineRecord {
            id: self.id,
            company_id: self.company_id,
            title: self.title,
            area_id: self.area_id,
            sector_id: self.sector_id,
            responsibles: people(self.responsible_user_ids, self.responsible_partner_ids)?,
            recurrence: Recurrence::new(kind, self.every_days, &weekdays).map_err(corrupt)?,
            start_date: self.start_date,
            items: self
                .item_ids
                .into_iter()
                .zip(self.item_texts)
                .map(|(id, text)| ChecklistItem { id, text })
                .collect(),
            applies_from: self.applies_from,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

fn routines(rows: Vec<RoutineRow>) -> Result<Vec<Routine>, RepositoryError> {
    rows.into_iter().map(RoutineRow::into_routine).collect()
}

pub struct PgRoutineRepository {
    pool: PgPool,
}

impl PgRoutineRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RoutineRepository for PgRoutineRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Routine>, RepositoryError> {
        let row: Option<RoutineRow> = sqlx::query_as(concat!(
            routine_select!(),
            "WHERE r.company_id = $1 AND r.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(RoutineRow::into_routine).transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RoutineFilter,
        page: &PageRequest,
    ) -> Result<Page<Routine>, RepositoryError> {
        let responsible_of = filter.responsible_of.as_deref().map(split);
        let users = responsible_of.as_ref().map(|(users, _)| users.as_slice());
        let partners = responsible_of
            .as_ref()
            .map(|(_, partners)| partners.as_slice());
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM tasks.routines r ",
            routine_filter!()
        ))
        .bind(company_id)
        .bind(filter.area_id)
        .bind(filter.sector_id)
        .bind(users)
        .bind(partners)
        .bind(filter.include_removed)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<RoutineRow> = sqlx::query_as(concat!(
            routine_select!(),
            routine_filter!(),
            "ORDER BY lower(r.title), r.id LIMIT $7 OFFSET $8"
        ))
        .bind(company_id)
        .bind(filter.area_id)
        .bind(filter.sector_id)
        .bind(users)
        .bind(partners)
        .bind(filter.include_removed)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: routines(rows)?,
            total,
        })
    }

    async fn companies(&self) -> Result<Vec<Uuid>, RepositoryError> {
        let companies = sqlx::query_scalar(
            "SELECT r.company_id FROM tasks.routines r
             WHERE r.deleted_at IS NULL
             GROUP BY r.company_id
             ORDER BY (SELECT max(run.day) FROM tasks.routine_runs run
                       WHERE run.company_id = r.company_id) NULLS FIRST,
                      r.company_id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(companies)
    }

    async fn active(&self, company_id: Uuid) -> Result<Vec<Routine>, RepositoryError> {
        let rows: Vec<RoutineRow> = sqlx::query_as(concat!(
            routine_select!(),
            "WHERE r.company_id = $1 AND r.deleted_at IS NULL"
        ))
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        routines(rows)
    }
}
