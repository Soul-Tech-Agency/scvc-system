use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use sqlx::postgres::PgArguments;
use sqlx::query::QueryAs;
use uuid::Uuid;

use super::people;
use super::task_repository::split;
use crate::application::repositories::traits::routine_run_repository::{
    RoutineRunFilter, RoutineRunRepository,
};
use crate::enterprise::entities::routine_run::{Conclusion, RoutineRun, RunItem};

macro_rules! run_select {
    () => {
        "SELECT run.id, run.company_id, run.routine_id, run.day, run.title, run.area_id,
                run.sector_id, run.concluded_by, run.concluded_at, run.version, run.created_at,
                ARRAY(SELECT p.user_id FROM tasks.routine_run_responsibles p
                      WHERE p.run_id = run.id ORDER BY p.position) AS responsible_user_ids,
                ARRAY(SELECT p.partner_id FROM tasks.routine_run_responsibles p
                      WHERE p.run_id = run.id ORDER BY p.position) AS responsible_partner_ids,
                ARRAY(SELECT i.item_id FROM tasks.routine_run_items i
                      WHERE i.run_id = run.id ORDER BY i.position) AS item_ids,
                ARRAY(SELECT i.text FROM tasks.routine_run_items i
                      WHERE i.run_id = run.id ORDER BY i.position) AS item_texts,
                ARRAY(SELECT i.checked FROM tasks.routine_run_items i
                      WHERE i.run_id = run.id ORDER BY i.position) AS item_checks
         FROM tasks.routine_runs run "
    };
}

macro_rules! run_filter {
    () => {
        "WHERE run.company_id = $1
           AND ($2::uuid IS NULL OR run.routine_id = $2)
           AND ($3::date IS NULL OR run.day >= $3)
           AND ($4::date IS NULL OR run.day <= $4)
           AND ($5::text IS NULL OR $5 = CASE
                 WHEN run.status = 'done' THEN 'done'
                 WHEN run.day < $6 THEN 'not_done'
                 ELSE 'pending' END)
           AND ($7::uuid[] IS NULL OR EXISTS (
                 SELECT 1 FROM tasks.routine_run_responsibles p
                 WHERE p.run_id = run.id
                   AND (p.user_id = ANY($7) OR p.partner_id = ANY($8)))) "
    };
}

#[derive(sqlx::FromRow)]
struct RunRow {
    id: Uuid,
    company_id: Uuid,
    routine_id: Uuid,
    day: NaiveDate,
    title: String,
    area_id: Uuid,
    sector_id: Option<Uuid>,
    concluded_by: Option<Uuid>,
    concluded_at: Option<DateTime<Utc>>,
    version: i64,
    created_at: DateTime<Utc>,
    responsible_user_ids: Vec<Option<Uuid>>,
    responsible_partner_ids: Vec<Option<Uuid>>,
    item_ids: Vec<Uuid>,
    item_texts: Vec<String>,
    item_checks: Vec<bool>,
}

impl RunRow {
    fn into_run(self) -> Result<RoutineRun, RepositoryError> {
        Ok(RoutineRun {
            id: self.id,
            company_id: self.company_id,
            routine_id: self.routine_id,
            day: self.day,
            title: self.title,
            area_id: self.area_id,
            sector_id: self.sector_id,
            responsibles: people(self.responsible_user_ids, self.responsible_partner_ids)?,
            items: self
                .item_ids
                .into_iter()
                .zip(self.item_texts)
                .zip(self.item_checks)
                .map(|((item_id, text), checked)| RunItem {
                    item_id,
                    text,
                    checked,
                })
                .collect(),
            conclusion: self
                .concluded_by
                .zip(self.concluded_at)
                .map(|(by, at)| Conclusion { by, at }),
            version: self.version,
            created_at: self.created_at,
        })
    }
}

fn runs(rows: Vec<RunRow>) -> Result<Vec<RoutineRun>, RepositoryError> {
    rows.into_iter().map(RunRow::into_run).collect()
}

pub struct PgRoutineRunRepository {
    pool: PgPool,
}

impl PgRoutineRunRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct Binds<'a> {
    filter: &'a RoutineRunFilter,
    responsible_of: Option<(Vec<Uuid>, Vec<Uuid>)>,
}

impl Binds<'_> {
    fn bind<'q, O>(
        &'q self,
        query: QueryAs<'q, sqlx::Postgres, O, PgArguments>,
        company_id: Uuid,
    ) -> QueryAs<'q, sqlx::Postgres, O, PgArguments> {
        let responsible_of = self.responsible_of.as_ref();
        query
            .bind(company_id)
            .bind(self.filter.routine_id)
            .bind(self.filter.from)
            .bind(self.filter.to)
            .bind(self.filter.situation.map(|situation| situation.as_str()))
            .bind(self.filter.today)
            .bind(responsible_of.map(|(users, _)| users.as_slice()))
            .bind(responsible_of.map(|(_, partners)| partners.as_slice()))
    }
}

#[async_trait]
impl RoutineRunRepository for PgRoutineRunRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RoutineRun>, RepositoryError> {
        let row: Option<RunRow> = sqlx::query_as(concat!(
            run_select!(),
            "WHERE run.company_id = $1 AND run.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(RunRow::into_run).transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<RoutineRun>, RepositoryError> {
        let rows: Vec<RunRow> = sqlx::query_as(concat!(
            run_select!(),
            "WHERE run.company_id = $1 AND run.id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        runs(rows)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RoutineRunFilter,
        page: &PageRequest,
    ) -> Result<Page<RoutineRun>, RepositoryError> {
        let binds = Binds {
            filter,
            responsible_of: filter.responsible_of.as_deref().map(split),
        };
        let (total,): (i64,) = binds
            .bind(
                sqlx::query_as(concat!(
                    "SELECT count(*) FROM tasks.routine_runs run ",
                    run_filter!()
                )),
                company_id,
            )
            .fetch_one(&self.pool)
            .await?;
        let rows: Vec<RunRow> = binds
            .bind(
                sqlx::query_as(concat!(
                    run_select!(),
                    run_filter!(),
                    "ORDER BY run.day DESC, lower(run.title), run.id LIMIT $9 OFFSET $10"
                )),
                company_id,
            )
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        Ok(Page {
            items: runs(rows)?,
            total,
        })
    }

    async fn on_day(
        &self,
        company_id: Uuid,
        day: NaiveDate,
    ) -> Result<Vec<RoutineRun>, RepositoryError> {
        let rows: Vec<RunRow> = sqlx::query_as(concat!(
            run_select!(),
            "WHERE run.company_id = $1 AND run.day = $2 ORDER BY lower(run.title), run.id"
        ))
        .bind(company_id)
        .bind(day)
        .fetch_all(&self.pool)
        .await?;
        runs(rows)
    }

    async fn made(
        &self,
        company_id: Uuid,
        from: NaiveDate,
    ) -> Result<HashSet<(Uuid, NaiveDate)>, RepositoryError> {
        let made: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT routine_id, day FROM tasks.routine_runs WHERE company_id = $1 AND day >= $2",
        )
        .bind(company_id)
        .bind(from)
        .fetch_all(&self.pool)
        .await?;
        Ok(made.into_iter().collect())
    }
}
