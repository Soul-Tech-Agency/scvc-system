use std::collections::HashMap;
use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt, subject_hash};
use crate::application::repositories::traits::purged_subject_repository::PurgedSubjectRepository;
use crate::enterprise::entities::PurgedSubject;
use crate::enterprise::value_objects::SubjectKind;

#[derive(FromRow)]
struct PurgedSubjectRow {
    subject_hash: String,
    kind: String,
    replacement_id: Option<Uuid>,
    purged_at: DateTime<Utc>,
}

impl PurgedSubjectRow {
    fn into_subject(self, subject_id: Uuid) -> Result<PurgedSubject, RepositoryError> {
        PurgedSubject::restore(
            subject_id,
            SubjectKind::from_str(&self.kind).map_err(corrupt)?,
            self.replacement_id,
            self.purged_at,
        )
        .map_err(corrupt)
    }
}

pub(crate) struct PgPurgedSubjectRepository {
    pool: PgPool,
}

impl PgPurgedSubjectRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PurgedSubjectRepository for PgPurgedSubjectRepository {
    async fn find(&self, ids: &[Uuid]) -> Result<Vec<PurgedSubject>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let by_hash: HashMap<String, Uuid> =
            ids.iter().map(|id| (subject_hash(*id), *id)).collect();
        let hashes: Vec<&String> = by_hash.keys().collect();
        sqlx::query_as::<_, PurgedSubjectRow>(
            "SELECT subject_hash, kind, replacement_id, purged_at \
             FROM audit.purged_subjects WHERE subject_hash = ANY($1)",
        )
        .bind(&hashes)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .filter_map(|row| {
            by_hash
                .get(&row.subject_hash)
                .copied()
                .map(|id| row.into_subject(id))
        })
        .collect()
    }

    async fn record(&self, subject: &PurgedSubject) -> Result<PurgedSubject, RepositoryError> {
        let hash = subject_hash(subject.subject_id());
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('audit.subject:' || $1::text, 0))",
        )
        .bind(subject.subject_id())
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO audit.purged_subjects (subject_hash, kind, replacement_id, purged_at) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (subject_hash) DO NOTHING",
        )
        .bind(&hash)
        .bind(subject.kind().as_str())
        .bind(subject.replacement_id())
        .bind(subject.purged_at())
        .execute(&mut *tx)
        .await?;
        let stored = sqlx::query_as::<_, PurgedSubjectRow>(
            "SELECT subject_hash, kind, replacement_id, purged_at \
             FROM audit.purged_subjects WHERE subject_hash = $1",
        )
        .bind(&hash)
        .fetch_one(&mut *tx)
        .await?
        .into_subject(subject.subject_id())?;
        tx.commit().await?;
        Ok(stored)
    }

    async fn processed(&self, entry: &InboxEntry) -> Result<bool, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::contains(&mut conn, INBOX, entry).await
    }

    async fn finish(
        &self,
        entry: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}
