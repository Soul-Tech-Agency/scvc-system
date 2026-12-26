use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::OriginalName;
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::application::repositories::traits::task_file_repository::{Added, TaskFileRepository};
use crate::enterprise::entities::task_file::{MAX_FILES, TaskFile};

#[derive(sqlx::FromRow)]
struct TaskFileRow {
    id: Uuid,
    company_id: Uuid,
    task_id: Uuid,
    kind: String,
    content_type: String,
    size_bytes: i64,
    sha256: String,
    original_name: Option<String>,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
}

impl TaskFileRow {
    fn into_file(self) -> Result<TaskFile, RepositoryError> {
        Ok(TaskFile {
            id: self.id,
            company_id: self.company_id,
            task_id: self.task_id,
            kind: self.kind.parse().map_err(corrupt)?,
            content_type: self.content_type,
            size_bytes: self.size_bytes,
            sha256: self.sha256,
            original_name: self.original_name.as_deref().and_then(OriginalName::new),
            uploaded_by: self.uploaded_by,
            uploaded_at: self.uploaded_at,
            removal: None,
        })
    }
}

async fn kept(
    conn: &mut PgConnection,
    company_id: Uuid,
    task_id: Uuid,
) -> Result<Vec<TaskFile>, RepositoryError> {
    let rows: Vec<TaskFileRow> = sqlx::query_as(
        "SELECT id, company_id, task_id, kind, content_type, size_bytes, sha256, original_name,
                uploaded_by, uploaded_at
         FROM tasks.task_files
         WHERE company_id = $1 AND task_id = $2 AND removed_at IS NULL
         ORDER BY uploaded_at, id",
    )
    .bind(company_id)
    .bind(task_id)
    .fetch_all(conn)
    .await?;
    rows.into_iter().map(TaskFileRow::into_file).collect()
}

async fn lock_task(
    conn: &mut PgConnection,
    company_id: Uuid,
    task_id: Uuid,
) -> Result<bool, RepositoryError> {
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM tasks.tasks WHERE company_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(task_id)
    .fetch_optional(conn)
    .await?;
    Ok(locked.is_some())
}

pub struct PgTaskFileRepository {
    pool: PgPool,
}

impl PgTaskFileRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TaskFileRepository for PgTaskFileRepository {
    async fn of_task(
        &self,
        company_id: Uuid,
        task_id: Uuid,
    ) -> Result<Vec<TaskFile>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        kept(&mut conn, company_id, task_id).await
    }

    async fn is_saved(
        &self,
        company_id: Uuid,
        task_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        lock_task(&mut tx, company_id, task_id).await?;
        let saved: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM tasks.task_files WHERE company_id = $1 AND id = $2)",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(saved)
    }

    async fn add(
        &self,
        file: &TaskFile,
        action: ActionPerformed,
    ) -> Result<Added, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !lock_task(&mut tx, file.company_id, file.task_id).await? {
            return Err(conflict("task"));
        }
        let files = kept(&mut tx, file.company_id, file.task_id).await?;
        let taken = files.len();
        if let Some(same) = files.into_iter().find(|kept| kept.sha256 == file.sha256) {
            return Ok(Added::Same(same));
        }
        if taken >= MAX_FILES {
            return Ok(Added::Full);
        }
        sqlx::query(
            "INSERT INTO tasks.task_files
               (id, company_id, task_id, kind, content_type, size_bytes, sha256, original_name,
                uploaded_by, uploaded_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(file.id)
        .bind(file.company_id)
        .bind(file.task_id)
        .bind(file.kind.as_str())
        .bind(&file.content_type)
        .bind(file.size_bytes)
        .bind(&file.sha256)
        .bind(file.original_name.as_ref().map(OriginalName::as_str))
        .bind(file.uploaded_by)
        .bind(file.uploaded_at)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(Added::Saved)
    }

    async fn mark_removed(
        &self,
        file: &TaskFile,
        action: ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let Some(removal) = file.removal else {
            return Ok(false);
        };
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE tasks.task_files
             SET original_name = NULL, removed_by = $4, removed_at = $5
             WHERE company_id = $1 AND task_id = $2 AND id = $3 AND removed_at IS NULL",
        )
        .bind(file.company_id)
        .bind(file.task_id)
        .bind(file.id)
        .bind(removal.removed_by)
        .bind(removal.removed_at)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Ok(false);
        }
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }
}
