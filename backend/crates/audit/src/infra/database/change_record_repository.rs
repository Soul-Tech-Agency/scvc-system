use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{corrupt, passes_late_check};
use crate::application::repositories::traits::change_record_repository::{
    AnonymizedBatch, ChangeRecordFilter, ChangeRecordRepository,
};
use crate::application::repositories::traits::{LateCheck, RegisterOutcome};
use crate::enterprise::entities::{ChangeRecord, ChangeRecordFields, PurgedSubject};
use crate::enterprise::value_objects::{ActorKind, SubjectKind};

macro_rules! columns {
    () => {
        "id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id, \
    before, after, personal_fields, subject_ids, other_company_id, occurred_at, anonymized_at"
    };
}

const INSERT: &str = "
INSERT INTO audit.change_records
  (id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id, before, after,
   personal_fields, subject_ids, other_company_id, occurred_at, anonymized_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
ON CONFLICT (id, occurred_at) DO NOTHING";

macro_rules! conditions {
    () => {
        "
  AND ($2::timestamptz IS NULL OR occurred_at >= $2)
  AND ($3::timestamptz IS NULL OR occurred_at < $3)
  AND ($4::uuid IS NULL OR actor_id = $4)
  AND ($5::text IS NULL OR action = $5)
  AND ($6::text IS NULL OR entity = $6)
  AND ($7::uuid IS NULL OR entity_id = $7)
  AND ($8::uuid IS NULL OR request_id = $8)"
    };
}

macro_rules! own {
    () => {
        concat!(
            " FROM audit.change_records WHERE company_id = $1",
            conditions!()
        )
    };
}

macro_rules! received {
    () => {
        concat!(
            " FROM audit.change_records WHERE other_company_id = $1 \
              AND company_id IS DISTINCT FROM $1",
            conditions!()
        )
    };
}

const SAVE_ANONYMIZED: &str = "
UPDATE audit.change_records c
SET actor_id = u.actor_id,
    entity_id = u.entity_id,
    before = u.before,
    after = u.after,
    subject_ids = ARRAY(
      SELECT e::uuid FROM jsonb_array_elements_text(u.subject_ids) WITH ORDINALITY AS t(e, n) ORDER BY n
    ),
    anonymized_at = u.anonymized_at
FROM UNNEST($1::uuid[], $2::timestamptz[], $3::uuid[], $4::uuid[], $5::jsonb[], $6::jsonb[],
            $7::jsonb[], $8::timestamptz[])
  AS u(id, occurred_at, actor_id, entity_id, before, after, subject_ids, anonymized_at)
WHERE c.id = u.id AND c.occurred_at = u.occurred_at";

const TRUNCATE_ANONYMIZED_AT: &str = "
UPDATE audit.change_records r
SET anonymized_at = date_trunc('month', r.anonymized_at, 'UTC')
FROM (SELECT id, occurred_at FROM audit.change_records
      WHERE anonymized_at IS NOT NULL
        AND anonymized_at <> date_trunc('month', anonymized_at, 'UTC')
      LIMIT $1) AS t
WHERE r.id = t.id AND r.occurred_at = t.occurred_at";

const FIND: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM audit.change_records WHERE (company_id = $1 OR other_company_id = $1) AND id = $2"
);
const LIST: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM ((SELECT ",
    columns!(),
    own!(),
    " ORDER BY occurred_at DESC, id DESC LIMIT $9 + $10) UNION ALL (SELECT ",
    columns!(),
    received!(),
    " ORDER BY occurred_at DESC, id DESC LIMIT $9 + $10)) AS records \
     ORDER BY occurred_at DESC, id DESC LIMIT $9 OFFSET $10"
);
const COUNT: &str = concat!(
    "SELECT (SELECT count(*)",
    own!(),
    ") + (SELECT count(*)",
    received!(),
    ")"
);
const ANONYMIZABLE: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM audit.change_records \
             WHERE subject_ids @> ARRAY[$1::uuid] OR ($3 AND actor_id = $1) \
             ORDER BY occurred_at, id LIMIT $2 FOR UPDATE"
);

#[derive(FromRow)]
struct ChangeRecordRow {
    id: Uuid,
    request_id: Option<Uuid>,
    company_id: Option<Uuid>,
    actor_kind: String,
    actor_id: Option<Uuid>,
    action: String,
    entity: String,
    entity_id: Uuid,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
    personal_fields: Vec<String>,
    subject_ids: Vec<Uuid>,
    other_company_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

impl TryFrom<ChangeRecordRow> for ChangeRecord {
    type Error = RepositoryError;

    fn try_from(row: ChangeRecordRow) -> Result<Self, Self::Error> {
        ChangeRecord::restore(ChangeRecordFields {
            id: row.id,
            request_id: row.request_id,
            company_id: row.company_id,
            actor_kind: ActorKind::from_str(&row.actor_kind).map_err(corrupt)?,
            actor_id: row.actor_id,
            action: row.action,
            entity: row.entity,
            entity_id: row.entity_id,
            before: row.before,
            after: row.after,
            personal_fields: row.personal_fields,
            subject_ids: row.subject_ids,
            other_company_id: row.other_company_id,
            occurred_at: row.occurred_at,
            anonymized_at: row.anonymized_at,
        })
        .map_err(corrupt)
    }
}

pub(crate) struct PgChangeRecordRepository {
    pool: PgPool,
}

impl PgChangeRecordRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ChangeRecordRepository for PgChangeRecordRepository {
    async fn register(
        &self,
        record: &ChangeRecord,
        check: LateCheck<'_>,
    ) -> Result<RegisterOutcome, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !passes_late_check(&mut tx, check).await? {
            return Ok(RegisterOutcome::Stale);
        }
        let result = sqlx::query(INSERT)
            .bind(record.id())
            .bind(record.request_id())
            .bind(record.company_id())
            .bind(record.actor_kind().as_str())
            .bind(record.actor_id())
            .bind(record.action())
            .bind(record.entity())
            .bind(record.entity_id())
            .bind(record.before())
            .bind(record.after())
            .bind(record.personal_fields())
            .bind(record.subject_ids())
            .bind(record.other_company_id())
            .bind(record.occurred_at())
            .bind(record.anonymized_at())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(if result.rows_affected() == 1 {
            RegisterOutcome::Inserted
        } else {
            RegisterOutcome::Duplicate
        })
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ChangeRecord>, RepositoryError> {
        sqlx::query_as::<_, ChangeRecordRow>(FIND)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(ChangeRecord::try_from)
            .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ChangeRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<ChangeRecord>, RepositoryError> {
        let items = sqlx::query_as::<_, ChangeRecordRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.actor_id)
            .bind(filter.action.as_deref())
            .bind(filter.entity.as_deref())
            .bind(filter.entity_id)
            .bind(filter.request_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(ChangeRecord::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .persistent(false)
            .bind(company_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.actor_id)
            .bind(filter.action.as_deref())
            .bind(filter.entity.as_deref())
            .bind(filter.entity_id)
            .bind(filter.request_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page { items, total })
    }

    async fn anonymize_batch(
        &self,
        subject: &PurgedSubject,
        limit: i64,
        now: DateTime<Utc>,
    ) -> Result<AnonymizedBatch, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let mut records = sqlx::query_as::<_, ChangeRecordRow>(ANONYMIZABLE)
            .bind(subject.subject_id())
            .bind(limit)
            .bind(subject.kind() == SubjectKind::User)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(ChangeRecord::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let found = records.len() as u64;
        records.retain_mut(|record| record.anonymize(subject, Uuid::new_v4(), now));
        if records.is_empty() {
            return Ok(AnonymizedBatch { found, saved: 0 });
        }
        let ids: Vec<Uuid> = records.iter().map(ChangeRecord::id).collect();
        let occurred: Vec<DateTime<Utc>> = records.iter().map(ChangeRecord::occurred_at).collect();
        let actors: Vec<Option<Uuid>> = records.iter().map(ChangeRecord::actor_id).collect();
        let entities: Vec<Uuid> = records.iter().map(ChangeRecord::entity_id).collect();
        let before: Vec<Option<serde_json::Value>> = records
            .iter()
            .map(|record| record.before().cloned())
            .collect();
        let after: Vec<Option<serde_json::Value>> = records
            .iter()
            .map(|record| record.after().cloned())
            .collect();
        let subjects: Vec<serde_json::Value> = records
            .iter()
            .map(|record| serde_json::json!(record.subject_ids()))
            .collect();
        let anonymized: Vec<Option<DateTime<Utc>>> =
            records.iter().map(ChangeRecord::anonymized_at).collect();
        let result = sqlx::query(SAVE_ANONYMIZED)
            .bind(&ids)
            .bind(&occurred)
            .bind(&actors)
            .bind(&entities)
            .bind(&before)
            .bind(&after)
            .bind(&subjects)
            .bind(&anonymized)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(AnonymizedBatch {
            found,
            saved: result.rows_affected(),
        })
    }

    async fn truncate_anonymized_at(&self, limit: i64) -> Result<u64, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let result = sqlx::query(TRUNCATE_ANONYMIZED_AT)
            .bind(limit)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(result.rows_affected())
    }
}
