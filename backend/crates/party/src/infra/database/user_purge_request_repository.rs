use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry};
use shared_kernel::value_objects::Channel;
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::application::queries::corrupt;
use crate::application::repositories::UserPurgeRequestRepository;
use crate::enterprise::entities::UserPurgeRequest;
use crate::enterprise::value_objects::UserPurgeStatus;

const INBOX: &str = "party.inbox";

#[derive(FromRow)]
struct UserPurgeRequestRow {
    id: Uuid,
    user_id: Uuid,
    channel: String,
    status: String,
    purge_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl UserPurgeRequestRow {
    fn into_request(self) -> Result<UserPurgeRequest, RepositoryError> {
        UserPurgeRequest::restore(
            self.id,
            self.user_id,
            Channel::from_str(&self.channel).map_err(corrupt)?,
            UserPurgeStatus::from_str(&self.status).map_err(corrupt)?,
            self.purge_at,
            self.created_at,
        )
        .map_err(corrupt)
    }
}

const FIND_OPEN: &str = "
SELECT id, user_id, channel, status, purge_at, created_at
FROM party.user_purge_requests
WHERE user_id = $1 AND status IN ('awaiting_code', 'scheduled')";

const FIND_BY_ID: &str = "
SELECT id, user_id, channel, status, purge_at, created_at
FROM party.user_purge_requests
WHERE id = $1";

const FIND_DUE: &str = "
SELECT id, user_id, channel, status, purge_at, created_at
FROM party.user_purge_requests
WHERE status = 'scheduled' AND purge_at <= $1
ORDER BY purge_at, id
LIMIT 100";

const DELETE_AWAITING: &str = "
DELETE FROM party.user_purge_requests
WHERE id = $1 AND status = 'awaiting_code'";

const INSERT: &str = "
INSERT INTO party.user_purge_requests (id, user_id, channel, status, purge_at, created_at)
VALUES ($1, $2, $3, $4, $5, $6)";

const UPDATE: &str = "
UPDATE party.user_purge_requests SET status = $3, purge_at = $4
WHERE id = $1 AND status = $2";

pub(crate) struct PgUserPurgeRequestRepository {
    pool: PgPool,
}

impl PgUserPurgeRequestRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn find_one(
        &self,
        sql: &'static str,
        id: Uuid,
    ) -> Result<Option<UserPurgeRequest>, RepositoryError> {
        sqlx::query_as::<_, UserPurgeRequestRow>(sql)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(UserPurgeRequestRow::into_request)
            .transpose()
    }
}

#[async_trait]
impl UserPurgeRequestRepository for PgUserPurgeRequestRepository {
    async fn find_open(&self, user_id: Uuid) -> Result<Option<UserPurgeRequest>, RepositoryError> {
        self.find_one(FIND_OPEN, user_id).await
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<UserPurgeRequest>, RepositoryError> {
        self.find_one(FIND_BY_ID, id).await
    }

    async fn find_due(&self, now: DateTime<Utc>) -> Result<Vec<UserPurgeRequest>, RepositoryError> {
        sqlx::query_as::<_, UserPurgeRequestRow>(FIND_DUE)
            .bind(now)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(UserPurgeRequestRow::into_request)
            .collect()
    }

    async fn register(
        &self,
        request: &UserPurgeRequest,
        replaced: Option<Uuid>,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(id) = replaced {
            sqlx::query(DELETE_AWAITING)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(INSERT)
            .bind(request.id())
            .bind(request.user_id())
            .bind(request.channel().as_str())
            .bind(request.status().as_str())
            .bind(request.purge_at())
            .bind(request.created_at())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, events).await?;
        Ok(tx.commit().await?)
    }

    async fn update(
        &self,
        request: &UserPurgeRequest,
        from: UserPurgeStatus,
        action: &ActionPerformed,
        entry: Option<&InboxEntry>,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(entry) = entry
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(false);
        }
        let updated = sqlx::query(UPDATE)
            .bind(request.id())
            .bind(from.as_str())
            .bind(request.status().as_str())
            .bind(request.purge_at())
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if updated == 0 {
            return Err(RepositoryError::Conflict(
                "user_purge_requests_status".into(),
            ));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let recorded = inbox::record(&mut tx, INBOX, entry).await?;
        tx.commit().await?;
        Ok(recorded)
    }
}
