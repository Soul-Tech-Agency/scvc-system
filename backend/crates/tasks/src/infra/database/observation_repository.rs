use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::observation_repository::{
    ObservationFilter, ObservationRepository,
};
use crate::enterprise::entities::observation::{Observation, ObservationRecord};
use crate::enterprise::value_objects::record_of::RecordOf;

macro_rules! observation_select {
    () => {
        "SELECT o.id, o.company_id, o.date,
                CASE WHEN ro.run_id IS NULL THEN o.record_of ELSE 'routine_run' END AS record_of,
                COALESCE(ro.run_id, o.record_of_id) AS record_of_id, o.sector_id, o.point,
                o.text, o.situation, o.author_id, o.version, o.created_at
         FROM tasks.observations o
         LEFT JOIN tasks.routine_run_observations ro ON ro.observation_id = o.id "
    };
}

macro_rules! observation_filter {
    () => {
        "LEFT JOIN tasks.sectors s ON s.id = o.sector_id
         LEFT JOIN tasks.tasks t ON o.record_of = 'task' AND t.id = o.record_of_id
         WHERE o.company_id = $1
           AND ($2::date IS NULL OR o.date >= $2)
           AND ($3::date IS NULL OR o.date <= $3)
           AND ($4::uuid IS NULL OR COALESCE(s.area_id, t.area_id) = $4)
           AND ($5::uuid IS NULL OR o.sector_id = $5)
           AND (cardinality($6::text[]) = 0 OR o.situation = ANY($6))
           AND ($7::uuid IS NULL OR o.author_id = $7)
           AND ($8::uuid IS NULL OR (o.record_of = 'task' AND o.record_of_id = $8))
           AND ($9::uuid IS NULL OR ro.run_id = $9)
           AND ($10::text IS NULL
                OR CASE WHEN ro.run_id IS NULL THEN o.record_of ELSE 'routine_run' END = $10) "
    };
}

#[derive(sqlx::FromRow)]
struct ObservationRow {
    id: Uuid,
    company_id: Uuid,
    date: NaiveDate,
    record_of: String,
    record_of_id: Option<Uuid>,
    sector_id: Option<Uuid>,
    point: Option<String>,
    text: String,
    situation: String,
    author_id: Uuid,
    version: i64,
    created_at: DateTime<Utc>,
}

impl ObservationRow {
    fn into_observation(self) -> Result<Observation, RepositoryError> {
        Observation::restore(ObservationRecord {
            id: self.id,
            company_id: self.company_id,
            date: self.date,
            record_of: RecordOf::restore(&self.record_of, self.record_of_id).map_err(corrupt)?,
            sector_id: self.sector_id,
            point: self.point,
            text: self.text,
            situation: self.situation.parse().map_err(corrupt)?,
            author_id: self.author_id,
            version: self.version,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

fn observations(rows: Vec<ObservationRow>) -> Result<Vec<Observation>, RepositoryError> {
    rows.into_iter()
        .map(ObservationRow::into_observation)
        .collect()
}

pub struct PgObservationRepository {
    pool: PgPool,
}

impl PgObservationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn bind_filter<'q, O>(
    query: sqlx::query::QueryAs<'q, sqlx::Postgres, O, sqlx::postgres::PgArguments>,
    company_id: Uuid,
    filter: &'q ObservationFilter,
    situations: &'q [&'static str],
) -> sqlx::query::QueryAs<'q, sqlx::Postgres, O, sqlx::postgres::PgArguments> {
    query
        .bind(company_id)
        .bind(filter.from)
        .bind(filter.to)
        .bind(filter.area_id)
        .bind(filter.sector_id)
        .bind(situations)
        .bind(filter.author_id)
        .bind(filter.task_id)
        .bind(filter.routine_run_id)
        .bind(filter.record_of.map(|kind| kind.as_str()))
}

#[async_trait]
impl ObservationRepository for PgObservationRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Observation>, RepositoryError> {
        let row: Option<ObservationRow> = sqlx::query_as(concat!(
            observation_select!(),
            "WHERE o.company_id = $1 AND o.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(ObservationRow::into_observation).transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ObservationFilter,
        page: &PageRequest,
    ) -> Result<Page<Observation>, RepositoryError> {
        let situations: Vec<&'static str> = filter
            .situations
            .iter()
            .map(|situation| situation.as_str())
            .collect();
        let (total,): (i64,) = bind_filter(
            sqlx::query_as(concat!(
                "SELECT count(*) FROM tasks.observations o
                 LEFT JOIN tasks.routine_run_observations ro ON ro.observation_id = o.id ",
                observation_filter!()
            )),
            company_id,
            filter,
            &situations,
        )
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<ObservationRow> = bind_filter(
            sqlx::query_as(concat!(
                observation_select!(),
                observation_filter!(),
                "ORDER BY o.date DESC, o.created_at DESC, o.id DESC LIMIT $11 OFFSET $12"
            )),
            company_id,
            filter,
            &situations,
        )
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: observations(rows)?,
            total,
        })
    }

    async fn on_day(
        &self,
        company_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<Observation>, RepositoryError> {
        let rows: Vec<ObservationRow> = sqlx::query_as(concat!(
            observation_select!(),
            "WHERE o.company_id = $1 AND o.date = $2 ORDER BY o.created_at, o.id"
        ))
        .bind(company_id)
        .bind(date)
        .fetch_all(&self.pool)
        .await?;
        observations(rows)
    }

    async fn last_observed(
        &self,
        company_id: Uuid,
        until: NaiveDate,
    ) -> Result<HashMap<Uuid, NaiveDate>, RepositoryError> {
        let rows: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT sector_id, max(date) FROM tasks.observations
             WHERE company_id = $1 AND sector_id IS NOT NULL AND date <= $2
             GROUP BY sector_id",
        )
        .bind(company_id)
        .bind(until)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }
}
