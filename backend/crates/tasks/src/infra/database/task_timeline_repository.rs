use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::storage::OriginalName;
use shared_kernel::{DomainError, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::task_timeline_repository::{
    TaskTimelineRepository, TimelineCursor, TimelineEntry, TimelineItem,
};
use crate::enterprise::entities::observation::{Observation, ObservationRecord};
use crate::enterprise::entities::task_comment::{TaskComment, TaskCommentRecord};
use crate::enterprise::value_objects::record_of::RecordOf;
use crate::enterprise::value_objects::timeline_kind::TimelineKind;

/// One branch per source, each one with the task, the cursor, the order and the limit, so a page
/// never reads more than a page of each (ADR 0054 D6). An event from `done` to `done` is a
/// conclusion older than the events. No condition on the task's status: with one, the planner may
/// read every concluded task of the company instead of the task's primary key.
pub(super) const PAGE: &str = r#"
SELECT * FROM (
  (SELECT 'comment' COLLATE "C" AS kind, c.created_at AS at, c.id, c.author_id AS person,
          true AS recorded, c.text, c.edited_at, c.version, NULL::date AS date,
          NULL::uuid AS sector_id, NULL::text AS point, NULL::text AS situation,
          NULL::text AS from_status, NULL::text AS to_status, NULL::text AS file_kind
   FROM tasks.task_comments c
   WHERE c.company_id = $1 AND c.task_id = $2
     AND c.created_at <= COALESCE($3::timestamptz, 'infinity'::timestamptz)
     AND ($3::timestamptz IS NULL
          OR (c.created_at, 'comment' COLLATE "C", c.id) < ($3, $4::text, $5::uuid))
   ORDER BY c.created_at DESC, c.id DESC LIMIT $6)
  UNION ALL
  (SELECT 'status' COLLATE "C", e.changed_at, e.id, e.changed_by,
          true, NULL, NULL, NULL, NULL,
          NULL, NULL, NULL,
          e.from_status, e.to_status, NULL
   FROM tasks.task_events e
   WHERE e.company_id = $1 AND e.task_id = $2 AND e.from_status <> e.to_status
     AND e.changed_at <= COALESCE($3::timestamptz, 'infinity'::timestamptz)
     AND ($3::timestamptz IS NULL
          OR (e.changed_at, 'status' COLLATE "C", e.id) < ($3, $4::text, $5::uuid))
   ORDER BY e.changed_at DESC, e.id DESC LIMIT $6)
  UNION ALL
  (SELECT 'observation' COLLATE "C", o.created_at, o.id, o.author_id,
          true, o.text, NULL, o.version, o.date,
          o.sector_id, o.point, o.situation,
          NULL, NULL, NULL
   FROM tasks.observations o
   WHERE o.company_id = $1 AND o.record_of = 'task' AND o.record_of_id = $2
     AND ($3::timestamptz IS NULL
          OR (o.created_at, 'observation' COLLATE "C", o.id) < ($3, $4::text, $5::uuid))
   ORDER BY o.created_at DESC, o.id DESC LIMIT $6)
  UNION ALL
  (SELECT 'created' COLLATE "C", first.at, t.id, first.changed_by,
          first.recorded, NULL, NULL, NULL, NULL,
          NULL, NULL, NULL,
          NULL, NULL, NULL
   FROM tasks.tasks t
   LEFT JOIN LATERAL (
     SELECT e.changed_at, e.changed_by FROM tasks.task_events e
     WHERE e.company_id = $1 AND e.task_id = $2 AND e.from_status IS NULL
     ORDER BY e.changed_at, e.id LIMIT 1
   ) event ON true
   CROSS JOIN LATERAL (
     SELECT COALESCE(event.changed_at, t.created_at) AS at, event.changed_by,
            event.changed_at IS NOT NULL AS recorded
   ) first
   WHERE t.company_id = $1 AND t.id = $2
     AND ($3::timestamptz IS NULL
          OR (first.at, 'created' COLLATE "C", t.id) < ($3, $4::text, $5::uuid)))
  UNION ALL
  (SELECT 'concluded' COLLATE "C", old.at, t.id, NULL,
          false, NULL, NULL, NULL, (old.at AT TIME ZONE 'America/Sao_Paulo')::date,
          NULL, NULL, NULL,
          NULL, NULL, NULL
   FROM tasks.tasks t
   LEFT JOIN LATERAL (
     SELECT e.from_status, e.changed_at FROM tasks.task_events e
     WHERE e.company_id = $1 AND e.task_id = $2 AND e.to_status = 'done'
     ORDER BY e.changed_at, e.id LIMIT 1
   ) event ON true
   CROSS JOIN LATERAL (
     SELECT CASE
       WHEN event.from_status = 'done' THEN event.changed_at
       WHEN event.changed_at IS NULL THEN
         ((t.concluded_on + 1)::timestamp AT TIME ZONE 'America/Sao_Paulo')
         - interval '1 microsecond'
     END AS at
   ) old
   WHERE t.company_id = $1 AND t.id = $2 AND old.at IS NOT NULL
     AND ($3::timestamptz IS NULL
          OR (old.at, 'concluded' COLLATE "C", t.id) < ($3, $4::text, $5::uuid)))
  UNION ALL
  (SELECT 'file_added' COLLATE "C", f.uploaded_at, f.id, f.uploaded_by,
          true, f.original_name, NULL, NULL, NULL,
          NULL, NULL, NULL,
          NULL, NULL, f.kind
   FROM tasks.task_files f
   WHERE f.company_id = $1 AND f.task_id = $2
     AND f.uploaded_at <= COALESCE($3::timestamptz, 'infinity'::timestamptz)
     AND ($3::timestamptz IS NULL
          OR (f.uploaded_at, 'file_added' COLLATE "C", f.id) < ($3, $4::text, $5::uuid))
   ORDER BY f.uploaded_at DESC, f.id DESC LIMIT $6)
  UNION ALL
  (SELECT 'file_removed' COLLATE "C", f.removed_at, f.id, f.removed_by,
          true, NULL, NULL, NULL, NULL,
          NULL, NULL, NULL,
          NULL, NULL, f.kind
   FROM tasks.task_files f
   WHERE f.company_id = $1 AND f.task_id = $2 AND f.removed_at IS NOT NULL
     AND f.removed_at <= COALESCE($3::timestamptz, 'infinity'::timestamptz)
     AND ($3::timestamptz IS NULL
          OR (f.removed_at, 'file_removed' COLLATE "C", f.id) < ($3, $4::text, $5::uuid))
   ORDER BY f.removed_at DESC, f.id DESC LIMIT $6)
) entries
ORDER BY at DESC, kind COLLATE "C" DESC, id DESC
LIMIT $6"#;

#[derive(sqlx::FromRow)]
struct EntryRow {
    kind: String,
    at: DateTime<Utc>,
    id: Uuid,
    person: Option<Uuid>,
    recorded: bool,
    text: Option<String>,
    edited_at: Option<DateTime<Utc>>,
    version: Option<i64>,
    date: Option<NaiveDate>,
    sector_id: Option<Uuid>,
    point: Option<String>,
    situation: Option<String>,
    from_status: Option<String>,
    to_status: Option<String>,
    file_kind: Option<String>,
}

fn expected<T>(value: Option<T>) -> Result<T, DomainError> {
    value.ok_or_else(|| DomainError::Invalid {
        field: "timeline",
        message: "Entrada do histórico inválida.".to_string(),
    })
}

impl EntryRow {
    fn into_entry(self, company_id: Uuid, task_id: Uuid) -> Result<TimelineEntry, DomainError> {
        let item = match self.kind.parse()? {
            TimelineKind::Comment => {
                TimelineItem::Comment(TaskComment::restore(TaskCommentRecord {
                    id: self.id,
                    company_id,
                    task_id,
                    text: expected(self.text)?,
                    author_id: expected(self.person)?,
                    created_at: self.at,
                    edited_at: self.edited_at,
                    version: expected(self.version)?,
                }))
            }
            TimelineKind::Observation => {
                TimelineItem::Observation(Box::new(Observation::restore(ObservationRecord {
                    id: self.id,
                    company_id,
                    date: expected(self.date)?,
                    record_of: RecordOf::Task(task_id),
                    sector_id: self.sector_id,
                    point: self.point,
                    text: expected(self.text)?,
                    situation: expected(self.situation)?.parse()?,
                    author_id: expected(self.person)?,
                    version: expected(self.version)?,
                    created_at: self.at,
                })?))
            }
            TimelineKind::Created => TimelineItem::Created {
                by: self.person,
                recorded: self.recorded,
            },
            TimelineKind::Status => TimelineItem::Status {
                from: expected(self.from_status)?.parse()?,
                to: expected(self.to_status)?.parse()?,
                by: self.person,
            },
            TimelineKind::Concluded => TimelineItem::Concluded(expected(self.date)?),
            TimelineKind::FileAdded => TimelineItem::FileAdded {
                kind: expected(self.file_kind)?.parse()?,
                name: self.text.as_deref().and_then(OriginalName::new),
                by: expected(self.person)?,
            },
            TimelineKind::FileRemoved => TimelineItem::FileRemoved {
                kind: expected(self.file_kind)?.parse()?,
                by: expected(self.person)?,
            },
        };
        Ok(TimelineEntry {
            id: self.id,
            at: self.at,
            item,
        })
    }
}

pub struct PgTaskTimelineRepository {
    pool: PgPool,
}

impl PgTaskTimelineRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TaskTimelineRepository for PgTaskTimelineRepository {
    async fn page(
        &self,
        company_id: Uuid,
        task_id: Uuid,
        after: Option<TimelineCursor>,
        limit: i64,
    ) -> Result<Vec<TimelineEntry>, RepositoryError> {
        let rows: Vec<EntryRow> = sqlx::query_as(PAGE)
            .bind(company_id)
            .bind(task_id)
            .bind(after.map(|cursor| cursor.at))
            .bind(after.map(|cursor| cursor.kind.as_str()))
            .bind(after.map(|cursor| cursor.id))
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter()
            .map(|row| row.into_entry(company_id, task_id).map_err(corrupt))
            .collect()
    }
}
