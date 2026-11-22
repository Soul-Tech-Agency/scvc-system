use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{corrupt, passes_late_check};
use crate::application::repositories::traits::request_record_repository::{
    RequestRecordFilter, RequestRecordRepository,
};
use crate::application::repositories::traits::{LateCheck, RegisterOutcome};
use crate::enterprise::entities::{PurgedSubject, RequestRecord, RequestRecordFields};
use crate::enterprise::value_objects::ActorKind;

macro_rules! columns {
    () => {
        "id, request_id, company_id, actor_kind, actor_id, method, route, params, \
    status, duration_ms, ip, user_agent, occurred_at, anonymized_at"
    };
}

const INSERT: &str = "
INSERT INTO audit.request_records
  (id, request_id, company_id, actor_kind, actor_id, method, route, params, status, duration_ms,
   ip, user_agent, occurred_at, anonymized_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
ON CONFLICT (id, occurred_at) DO NOTHING";

macro_rules! filter {
    () => {
        "
WHERE company_id = $1
  AND ($2::timestamptz IS NULL OR occurred_at >= $2)
  AND ($3::timestamptz IS NULL OR occurred_at < $3)
  AND ($4::uuid IS NULL OR actor_id = $4)
  AND ($5::text IS NULL OR route = $5)
  AND ($6::text IS NULL OR method = $6)
  AND ($7::smallint IS NULL OR status = $7)
  AND ($8::uuid IS NULL OR request_id = $8)"
    };
}

const SAVE_ANONYMIZED: &str = "
UPDATE audit.request_records r
SET actor_id = u.actor_id, ip = NULL, user_agent = NULL,
    anonymized_at = date_trunc('month', COALESCE(r.anonymized_at, u.anonymized_at), 'UTC')
FROM UNNEST($1::uuid[], $2::timestamptz[], $3::timestamptz[], $4::uuid[])
  AS u(id, occurred_at, anonymized_at, actor_id)
WHERE r.id = u.id AND r.occurred_at = u.occurred_at AND r.actor_id = $5";

const SAVE_CLEARED: &str = "
UPDATE audit.request_records r
SET ip = NULL, user_agent = NULL,
    anonymized_at = date_trunc('month', COALESCE(r.anonymized_at, u.anonymized_at), 'UTC')
FROM UNNEST($1::uuid[], $2::timestamptz[], $3::timestamptz[]) AS u(id, occurred_at, anonymized_at)
WHERE r.id = u.id AND r.occurred_at = u.occurred_at AND r.actor_kind = 'anonymous'";

const TRUNCATE_ANONYMIZED_AT: &str = "
UPDATE audit.request_records r
SET anonymized_at = date_trunc('month', r.anonymized_at, 'UTC')
FROM (SELECT id, occurred_at FROM audit.request_records
      WHERE anonymized_at IS NOT NULL
        AND anonymized_at <> date_trunc('month', anonymized_at, 'UTC')
      LIMIT $1) AS t
WHERE r.id = t.id AND r.occurred_at = t.occurred_at";

const FIND: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM audit.request_records WHERE company_id = $1 AND id = $2"
);
const LIST: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM audit.request_records ",
    filter!(),
    " \
             ORDER BY occurred_at DESC, id DESC LIMIT $9 OFFSET $10"
);
const COUNT: &str = concat!("SELECT count(*) FROM audit.request_records ", filter!());
const ANONYMIZABLE: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM audit.request_records WHERE actor_id = $1 LIMIT $2"
);
const SIGN_IN_REQUESTS: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM audit.request_records \
             WHERE actor_kind = 'anonymous' AND (ip IS NOT NULL OR user_agent IS NOT NULL) \
               AND request_id IN (SELECT request_id FROM audit.change_records \
                                  WHERE subject_ids @> ARRAY[$1::uuid] AND request_id IS NOT NULL) \
             LIMIT $2"
);

#[derive(FromRow)]
struct RequestRecordRow {
    id: Uuid,
    request_id: Uuid,
    company_id: Option<Uuid>,
    actor_kind: String,
    actor_id: Option<Uuid>,
    method: String,
    route: String,
    params: serde_json::Value,
    status: i16,
    duration_ms: i32,
    ip: Option<String>,
    user_agent: Option<String>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

impl TryFrom<RequestRecordRow> for RequestRecord {
    type Error = RepositoryError;

    fn try_from(row: RequestRecordRow) -> Result<Self, Self::Error> {
        RequestRecord::restore(RequestRecordFields {
            id: row.id,
            request_id: row.request_id,
            company_id: row.company_id,
            actor_kind: ActorKind::from_str(&row.actor_kind).map_err(corrupt)?,
            actor_id: row.actor_id,
            method: row.method,
            route: row.route,
            params: row.params,
            status: row.status,
            duration_ms: row.duration_ms,
            ip: row.ip,
            user_agent: row.user_agent,
            occurred_at: row.occurred_at,
            anonymized_at: row.anonymized_at,
        })
        .map_err(corrupt)
    }
}

pub(crate) struct PgRequestRecordRepository {
    pool: PgPool,
}

impl PgRequestRecordRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RequestRecordRepository for PgRequestRecordRepository {
    async fn register(
        &self,
        record: &RequestRecord,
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
            .bind(record.method())
            .bind(record.route())
            .bind(record.params())
            .bind(record.status())
            .bind(record.duration_ms())
            .bind(record.ip())
            .bind(record.user_agent())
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
    ) -> Result<Option<RequestRecord>, RepositoryError> {
        sqlx::query_as::<_, RequestRecordRow>(FIND)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(RequestRecord::try_from)
            .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RequestRecordFilter,
        page: &PageRequest,
    ) -> Result<Page<RequestRecord>, RepositoryError> {
        let items = sqlx::query_as::<_, RequestRecordRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.actor_id)
            .bind(filter.route.as_deref())
            .bind(filter.method.as_deref())
            .bind(filter.status)
            .bind(filter.request_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(RequestRecord::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .persistent(false)
            .bind(company_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.actor_id)
            .bind(filter.route.as_deref())
            .bind(filter.method.as_deref())
            .bind(filter.status)
            .bind(filter.request_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page { items, total })
    }

    async fn anonymizable(
        &self,
        subject_id: Uuid,
        limit: i64,
    ) -> Result<Vec<RequestRecord>, RepositoryError> {
        sqlx::query_as::<_, RequestRecordRow>(ANONYMIZABLE)
            .bind(subject_id)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(RequestRecord::try_from)
            .collect()
    }

    async fn save_anonymized(
        &self,
        subject: &PurgedSubject,
        records: &[RequestRecord],
    ) -> Result<u64, RepositoryError> {
        let ids: Vec<Uuid> = records.iter().map(RequestRecord::id).collect();
        let occurred: Vec<DateTime<Utc>> = records.iter().map(RequestRecord::occurred_at).collect();
        let anonymized: Vec<Option<DateTime<Utc>>> =
            records.iter().map(RequestRecord::anonymized_at).collect();
        let actors: Vec<Option<Uuid>> = records.iter().map(RequestRecord::actor_id).collect();
        let mut tx = self.pool.begin().await?;
        let result = sqlx::query(SAVE_ANONYMIZED)
            .bind(&ids)
            .bind(&occurred)
            .bind(&anonymized)
            .bind(&actors)
            .bind(subject.subject_id())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(result.rows_affected())
    }

    async fn sign_in_requests(
        &self,
        user_id: Uuid,
        limit: i64,
    ) -> Result<Vec<RequestRecord>, RepositoryError> {
        sqlx::query_as::<_, RequestRecordRow>(SIGN_IN_REQUESTS)
            .bind(user_id)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(RequestRecord::try_from)
            .collect()
    }

    async fn save_cleared(&self, records: &[RequestRecord]) -> Result<u64, RepositoryError> {
        let ids: Vec<Uuid> = records.iter().map(RequestRecord::id).collect();
        let occurred: Vec<DateTime<Utc>> = records.iter().map(RequestRecord::occurred_at).collect();
        let anonymized: Vec<Option<DateTime<Utc>>> =
            records.iter().map(RequestRecord::anonymized_at).collect();
        let result = sqlx::query(SAVE_CLEARED)
            .bind(&ids)
            .bind(&occurred)
            .bind(&anonymized)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected())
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
