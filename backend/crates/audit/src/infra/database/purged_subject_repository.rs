use std::collections::HashMap;
use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::{INBOX, corrupt, subject_hash};
use crate::application::repositories::traits::purged_subject_repository::{
    GroupedSubject, PurgedSubjectRepository,
};
use crate::enterprise::entities::PurgedSubject;
use crate::enterprise::value_objects::SubjectKind;

#[derive(FromRow)]
struct PurgedSubjectRow {
    subject_hash: String,
    kind: String,
    purged_at: DateTime<Utc>,
}

impl PurgedSubjectRow {
    fn into_subject(self, subject_id: Uuid) -> Result<PurgedSubject, RepositoryError> {
        Ok(PurgedSubject::restore(
            subject_id,
            SubjectKind::from_str(&self.kind).map_err(corrupt)?,
            self.purged_at,
        ))
    }
}

#[derive(FromRow)]
struct GroupedSubjectRow {
    subject_hash: String,
    kind: String,
    replacement_id: Uuid,
    purged_at: DateTime<Utc>,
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
            "SELECT subject_hash, kind, purged_at \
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
            "INSERT INTO audit.purged_subjects (subject_hash, kind, purged_at) \
             VALUES ($1, $2, $3) ON CONFLICT (subject_hash) DO NOTHING",
        )
        .bind(&hash)
        .bind(subject.kind().as_str())
        .bind(subject.purged_at())
        .execute(&mut *tx)
        .await?;
        let stored = sqlx::query_as::<_, PurgedSubjectRow>(
            "SELECT subject_hash, kind, purged_at \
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

    async fn grouped(
        &self,
        after: Option<&GroupedSubject>,
        limit: i64,
    ) -> Result<Vec<GroupedSubject>, RepositoryError> {
        Ok(sqlx::query_as::<_, GroupedSubjectRow>(
            "SELECT subject_hash, kind, replacement_id, purged_at FROM audit.purged_subjects \
             WHERE kind IN ('user', 'partner') AND replacement_id IS NOT NULL \
               AND ($1::timestamptz IS NULL OR (purged_at, subject_hash) > ($1, $2::text)) \
             ORDER BY purged_at, subject_hash LIMIT $3",
        )
        .bind(after.map(|group| group.purged_at))
        .bind(after.map(|group| group.subject_hash.as_str()))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            Ok(GroupedSubject {
                kind: SubjectKind::from_str(&row.kind).map_err(corrupt)?,
                subject_hash: row.subject_hash,
                replacement_id: row.replacement_id,
                purged_at: row.purged_at,
            })
        })
        .collect::<Result<_, RepositoryError>>()?)
    }

    async fn ungroup(
        &self,
        subject: &GroupedSubject,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let result = sqlx::query(
            "UPDATE audit.purged_subjects SET replacement_id = NULL \
             WHERE subject_hash = $1 AND replacement_id = $2",
        )
        .bind(&subject.subject_hash)
        .bind(subject.replacement_id)
        .execute(&mut *tx)
        .await?;
        if result.rows_affected() == 0 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_action(&self, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
