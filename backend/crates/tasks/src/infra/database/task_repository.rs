use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{corrupt, like_pattern};
use crate::application::repositories::traits::task_repository::{
    TaskFilter, TaskNotice, TaskRepository,
};
use crate::enterprise::entities::task::{Task, TaskRecord};
use crate::enterprise::value_objects::person_ref::{Me, PersonRef};
use crate::enterprise::value_objects::task_origin::TaskOrigin;

macro_rules! task_select {
    () => {
        "SELECT t.id, t.company_id, t.number, t.title, t.description, t.notes, t.area_id,
                t.sector_id, t.requester_id,
                ARRAY(SELECT r.user_id FROM tasks.task_responsibles r
                      WHERE r.task_id = t.id ORDER BY r.position) AS responsible_user_ids,
                ARRAY(SELECT r.partner_id FROM tasks.task_responsibles r
                      WHERE r.task_id = t.id ORDER BY r.position) AS responsible_partner_ids,
                t.priority, t.deadline, t.status, t.concluded_on, t.cancel_reason, t.origin,
                t.origin_id, t.version, t.created_at
         FROM tasks.tasks t "
    };
}

macro_rules! task_filter {
    () => {
        "WHERE t.company_id = $1
           AND (cardinality($2::text[]) = 0 OR t.status = ANY($2))
           AND ($3::text IS NULL OR (CASE
                 WHEN t.deadline IS NULL THEN NULL
                 WHEN t.status IN ('to_do', 'in_progress') THEN
                   CASE WHEN t.deadline > $14 THEN 'on_schedule'
                        WHEN t.deadline = $14 THEN 'due_today'
                        ELSE 'overdue' END
                 WHEN t.status = 'done' THEN
                   CASE WHEN t.concluded_on <= t.deadline THEN 'on_time' ELSE 'late' END
               END) = $3)
           AND ($4::uuid IS NULL OR t.area_id = $4)
           AND ($5::uuid IS NULL OR t.sector_id = $5)
           AND ($6::uuid[] IS NULL OR EXISTS (
                 SELECT 1 FROM tasks.task_responsibles r
                 WHERE r.task_id = t.id
                   AND (r.user_id = ANY($6) OR r.partner_id = ANY($15))))
           AND ($7::uuid IS NULL OR t.requester_id = $7)
           AND ($8::text IS NULL OR t.priority = $8)
           AND ($9::uuid[] IS NULL OR EXISTS (
                 SELECT 1 FROM tasks.task_responsibles r
                 WHERE r.task_id = t.id
                   AND (r.user_id = ANY($9) OR r.partner_id = ANY($16))))
           AND ($10::date IS NULL OR (t.created_at AT TIME ZONE 'America/Sao_Paulo')::date >= $10)
           AND ($11::date IS NULL OR (t.created_at AT TIME ZONE 'America/Sao_Paulo')::date <= $11)
           AND ($12::text IS NULL OR t.title ILIKE $12 OR t.number = $13::bigint)
           AND (NOT $17::bool OR t.area_id IS NULL) "
    };
}

/// The row `r` of the caller (`$2`) is one someone else gave him and he hasn't opened.
macro_rules! unseen {
    () => {
        "r.assigned_at IS NOT NULL AND r.seen_at IS NULL AND r.assigned_by IS DISTINCT FROM $2"
    };
}

#[derive(sqlx::FromRow)]
struct TaskRow {
    id: Uuid,
    company_id: Uuid,
    number: i64,
    title: String,
    description: Option<String>,
    notes: Option<String>,
    area_id: Option<Uuid>,
    sector_id: Option<Uuid>,
    requester_id: Uuid,
    responsible_user_ids: Vec<Option<Uuid>>,
    responsible_partner_ids: Vec<Option<Uuid>>,
    priority: String,
    deadline: Option<NaiveDate>,
    status: String,
    concluded_on: Option<NaiveDate>,
    cancel_reason: Option<String>,
    origin: String,
    origin_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
}

impl TaskRow {
    fn into_task(self) -> Result<Task, RepositoryError> {
        Task::restore(TaskRecord {
            id: self.id,
            company_id: self.company_id,
            number: self.number,
            title: self.title,
            description: self.description,
            notes: self.notes,
            area_id: self.area_id,
            sector_id: self.sector_id,
            requester_id: self.requester_id,
            responsibles: self
                .responsible_user_ids
                .into_iter()
                .zip(self.responsible_partner_ids)
                .map(|(user_id, partner_id)| PersonRef::restore(user_id, partner_id))
                .collect::<Result<_, _>>()
                .map_err(corrupt)?,
            priority: self.priority.parse().map_err(corrupt)?,
            deadline: self.deadline,
            status: self.status.parse().map_err(corrupt)?,
            concluded_on: self.concluded_on,
            cancel_reason: self.cancel_reason,
            origin: TaskOrigin::restore(&self.origin, self.origin_id).map_err(corrupt)?,
            version: self.version,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

fn tasks(rows: Vec<TaskRow>) -> Result<Vec<Task>, RepositoryError> {
    rows.into_iter().map(TaskRow::into_task).collect()
}

pub struct PgTaskRepository {
    pool: PgPool,
}

impl PgTaskRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct Binds<'a> {
    statuses: Vec<&'static str>,
    situation: Option<&'static str>,
    priority: Option<&'static str>,
    search: Option<String>,
    number: Option<i64>,
    responsible_of: Option<(Vec<Uuid>, Vec<Uuid>)>,
    any_responsible_of: Option<(Vec<Uuid>, Vec<Uuid>)>,
    filter: &'a TaskFilter,
}

pub(super) fn split(people: &[PersonRef]) -> (Vec<Uuid>, Vec<Uuid>) {
    (
        people
            .iter()
            .filter_map(|person| person.user_id())
            .collect(),
        people
            .iter()
            .filter_map(|person| person.partner_id())
            .collect(),
    )
}

impl<'a> Binds<'a> {
    fn of(filter: &'a TaskFilter) -> Self {
        Self {
            statuses: filter
                .statuses
                .iter()
                .map(|status| status.as_str())
                .collect(),
            situation: filter.situation.map(|situation| situation.as_str()),
            priority: filter.priority.map(|priority| priority.as_str()),
            search: filter.search.as_deref().map(like_pattern),
            number: filter
                .search
                .as_deref()
                .and_then(|search| search.parse::<i64>().ok()),
            responsible_of: filter.responsible_of.as_deref().map(split),
            any_responsible_of: filter.any_responsible_of.as_deref().map(split),
            filter,
        }
    }

    fn bind<'q, O>(
        &'q self,
        query: sqlx::query::QueryAs<'q, sqlx::Postgres, O, sqlx::postgres::PgArguments>,
        company_id: Uuid,
    ) -> sqlx::query::QueryAs<'q, sqlx::Postgres, O, sqlx::postgres::PgArguments> {
        query
            .bind(company_id)
            .bind(&self.statuses)
            .bind(self.situation)
            .bind(self.filter.area_id)
            .bind(self.filter.sector_id)
            .bind(
                self.responsible_of
                    .as_ref()
                    .map(|(users, _)| users.as_slice()),
            )
            .bind(self.filter.requester_id)
            .bind(self.priority)
            .bind(
                self.any_responsible_of
                    .as_ref()
                    .map(|(users, _)| users.as_slice()),
            )
            .bind(self.filter.created_from)
            .bind(self.filter.created_to)
            .bind(self.search.as_deref())
            .bind(self.number)
            .bind(self.filter.today)
            .bind(
                self.responsible_of
                    .as_ref()
                    .map(|(_, partners)| partners.as_slice()),
            )
            .bind(
                self.any_responsible_of
                    .as_ref()
                    .map(|(_, partners)| partners.as_slice()),
            )
            .bind(self.filter.without_area)
    }
}

#[async_trait]
impl TaskRepository for PgTaskRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Task>, RepositoryError> {
        let row: Option<TaskRow> = sqlx::query_as(concat!(
            task_select!(),
            "WHERE t.company_id = $1 AND t.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(TaskRow::into_task).transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Task>, RepositoryError> {
        let rows: Vec<TaskRow> = sqlx::query_as(concat!(
            task_select!(),
            "WHERE t.company_id = $1 AND t.id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        tasks(rows)
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TaskFilter,
        page: &PageRequest,
    ) -> Result<Page<Task>, RepositoryError> {
        let binds = Binds::of(filter);
        let (total,): (i64,) = binds
            .bind(
                sqlx::query_as(concat!(
                    "SELECT count(*) FROM tasks.tasks t ",
                    task_filter!()
                )),
                company_id,
            )
            .fetch_one(&self.pool)
            .await?;
        let rows: Vec<TaskRow> = binds
            .bind(
                sqlx::query_as(concat!(
                    task_select!(),
                    task_filter!(),
                    "ORDER BY t.number DESC LIMIT $18 OFFSET $19"
                )),
                company_id,
            )
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        Ok(Page {
            items: tasks(rows)?,
            total,
        })
    }

    async fn list_mine(
        &self,
        company_id: Uuid,
        me: &Me,
        page: &PageRequest,
    ) -> Result<Page<Task>, RepositoryError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM tasks.tasks t
             WHERE t.company_id = $1 AND t.status IN ('to_do', 'in_progress')
               AND EXISTS (SELECT 1 FROM tasks.task_responsibles r
                           WHERE r.task_id = t.id
                             AND (r.user_id = $2 OR r.partner_id = $3))",
        )
        .bind(company_id)
        .bind(me.user_id)
        .bind(me.partner_id)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<TaskRow> = sqlx::query_as(concat!(
            task_select!(),
            "WHERE t.company_id = $1 AND t.status IN ('to_do', 'in_progress')
               AND EXISTS (SELECT 1 FROM tasks.task_responsibles r
                           WHERE r.task_id = t.id
                             AND (r.user_id = $2 OR r.partner_id = $3))
             ORDER BY t.deadline ASC NULLS LAST,
                      CASE t.priority WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END,
                      t.number
             LIMIT $4 OFFSET $5"
        ))
        .bind(company_id)
        .bind(me.user_id)
        .bind(me.partner_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: tasks(rows)?,
            total,
        })
    }

    async fn responsibles(&self, company_id: Uuid) -> Result<Vec<PersonRef>, RepositoryError> {
        let rows: Vec<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT DISTINCT r.user_id, r.partner_id
             FROM tasks.task_responsibles r
             JOIN tasks.tasks t ON t.id = r.task_id
             WHERE t.company_id = $1
             ORDER BY r.user_id, r.partner_id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(user_id, partner_id)| PersonRef::restore(user_id, partner_id).map_err(corrupt))
            .collect()
    }

    async fn for_month(
        &self,
        company_id: Uuid,
        first_day: NaiveDate,
        next_first_day: NaiveDate,
    ) -> Result<Vec<Task>, RepositoryError> {
        let rows: Vec<TaskRow> = sqlx::query_as(concat!(
            task_select!(),
            "WHERE t.company_id = $1
               AND (t.status IN ('to_do', 'in_progress')
                    OR (t.created_at >= ($2::date::timestamp AT TIME ZONE 'America/Sao_Paulo')
                        AND t.created_at < ($3::date::timestamp AT TIME ZONE 'America/Sao_Paulo'))
                    OR (t.status = 'done' AND t.concluded_on >= $2 AND t.concluded_on < $3))"
        ))
        .bind(company_id)
        .bind(first_day)
        .bind(next_first_day)
        .fetch_all(&self.pool)
        .await?;
        tasks(rows)
    }

    async fn opened_by(
        &self,
        company_id: Uuid,
        observation_ids: &[Uuid],
    ) -> Result<Vec<Task>, RepositoryError> {
        let rows: Vec<TaskRow> = sqlx::query_as(concat!(
            task_select!(),
            "WHERE t.company_id = $1 AND t.origin = 'observation' AND t.origin_id = ANY($2)"
        ))
        .bind(company_id)
        .bind(observation_ids)
        .fetch_all(&self.pool)
        .await?;
        tasks(rows)
    }

    async fn notice(
        &self,
        company_id: Uuid,
        me: &Me,
        today: NaiveDate,
    ) -> Result<TaskNotice, RepositoryError> {
        let (new, due_today, overdue, total): (i64, i64, i64, i64) = sqlx::query_as(concat!(
            "SELECT count(*) FILTER (WHERE mine.unseen),
                    count(*) FILTER (WHERE mine.deadline = $4),
                    count(*) FILTER (WHERE mine.deadline < $4),
                    count(*) FILTER (WHERE mine.unseen OR mine.deadline <= $4)
             FROM (
               SELECT t.deadline, bool_or(",
            unseen!(),
            ") AS unseen
               FROM tasks.tasks t
               JOIN tasks.task_responsibles r ON r.task_id = t.id
               WHERE t.company_id = $1 AND t.status IN ('to_do', 'in_progress')
                 AND (r.user_id = $2 OR r.partner_id = $3)
               GROUP BY t.id
             ) mine"
        ))
        .bind(company_id)
        .bind(me.user_id)
        .bind(me.partner_id)
        .bind(today)
        .fetch_one(&self.pool)
        .await?;
        Ok(TaskNotice {
            new,
            due_today,
            overdue,
            total,
        })
    }

    async fn new_among(
        &self,
        company_id: Uuid,
        me: &Me,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let ids: Vec<Uuid> = sqlx::query_scalar(concat!(
            "SELECT t.id
             FROM tasks.tasks t
             JOIN tasks.task_responsibles r ON r.task_id = t.id
             WHERE t.company_id = $1 AND t.id = ANY($4) AND t.status IN ('to_do', 'in_progress')
               AND (r.user_id = $2 OR r.partner_id = $3) AND ",
            unseen!()
        ))
        .bind(company_id)
        .bind(me.user_id)
        .bind(me.partner_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(ids.into_iter().collect())
    }

    async fn mark_seen(
        &self,
        company_id: Uuid,
        id: Uuid,
        me: &Me,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let marked = sqlx::query(concat!(
            "UPDATE tasks.task_responsibles r
             SET seen_at = $5
             FROM tasks.tasks t
             WHERE t.id = r.task_id AND t.company_id = $1 AND t.id = $4
               AND (r.user_id = $2 OR r.partner_id = $3) AND ",
            unseen!()
        ))
        .bind(company_id)
        .bind(me.user_id)
        .bind(me.partner_id)
        .bind(id)
        .bind(Utc::now())
        .execute(&mut *tx)
        .await?;
        if marked.rows_affected() > 0 {
            outbox::enqueue(&mut tx, &action, &[]).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
