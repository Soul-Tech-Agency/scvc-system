use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{self, Attempt, Stored};
use shared_kernel::{RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::conflict;
use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use crate::application::repositories::traits::task_comment_repository::TaskCommentRepository;
use crate::enterprise::entities::task_comment::{TaskComment, TaskCommentRecord};

#[derive(sqlx::FromRow)]
struct TaskCommentRow {
    id: Uuid,
    company_id: Uuid,
    task_id: Uuid,
    text: String,
    author_id: Uuid,
    created_at: DateTime<Utc>,
    edited_at: Option<DateTime<Utc>>,
    version: i64,
}

impl From<TaskCommentRow> for TaskComment {
    fn from(row: TaskCommentRow) -> Self {
        Self::restore(TaskCommentRecord {
            id: row.id,
            company_id: row.company_id,
            task_id: row.task_id,
            text: row.text,
            author_id: row.author_id,
            created_at: row.created_at,
            edited_at: row.edited_at,
            version: row.version,
        })
    }
}

pub struct PgTaskCommentRepository {
    pool: PgPool,
}

impl PgTaskCommentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TaskCommentRepository for PgTaskCommentRepository {
    async fn find(
        &self,
        company_id: Uuid,
        task_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TaskComment>, RepositoryError> {
        let row: Option<TaskCommentRow> = sqlx::query_as(
            "SELECT id, company_id, task_id, text, author_id, created_at, edited_at, version
             FROM tasks.task_comments
             WHERE company_id = $1 AND task_id = $2 AND id = $3",
        )
        .bind(company_id)
        .bind(task_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Into::into))
    }

    async fn saved_by(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
    }

    async fn add(
        &self,
        comment: &TaskComment,
        action: ActionPerformed,
        attempt: Option<&Attempt>,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(attempt) = attempt {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, comment.id()).await?;
        }
        sqlx::query(
            "INSERT INTO tasks.task_comments
               (id, company_id, task_id, text, author_id, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(comment.id())
        .bind(comment.company_id())
        .bind(comment.task_id())
        .bind(comment.text())
        .bind(comment.author_id())
        .bind(comment.created_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        comment: &TaskComment,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE tasks.task_comments
             SET text = $5, edited_at = $6, version = version + 1
             WHERE company_id = $1 AND task_id = $2 AND id = $3 AND version = $4",
        )
        .bind(comment.company_id())
        .bind(comment.task_id())
        .bind(comment.id())
        .bind(comment.version())
        .bind(comment.text())
        .bind(comment.edited_at())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict("task_comments"));
        }
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
