use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::conflict;
use crate::application::repositories::traits::task_step_repository::TaskStepRepository;
use crate::enterprise::entities::task_step::{
    MAX_STEPS, StepDone, TaskStep, TaskStepRecord, moved,
};

#[derive(sqlx::FromRow)]
struct TaskStepRow {
    id: Uuid,
    company_id: Uuid,
    task_id: Uuid,
    text: String,
    done_by: Option<Uuid>,
    done_at: Option<DateTime<Utc>>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    version: i64,
}

impl From<TaskStepRow> for TaskStep {
    fn from(row: TaskStepRow) -> Self {
        Self::restore(TaskStepRecord {
            id: row.id,
            company_id: row.company_id,
            task_id: row.task_id,
            text: row.text,
            done: row
                .done_by
                .zip(row.done_at)
                .map(|(by, at)| StepDone { by, at }),
            created_by: row.created_by,
            created_at: row.created_at,
            version: row.version,
        })
    }
}

pub struct PgTaskStepRepository {
    pool: PgPool,
}

impl PgTaskStepRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Every write of a task's steps waits for the previous one on the task's row.
async fn lock_task(
    conn: &mut PgConnection,
    company_id: Uuid,
    task_id: Uuid,
) -> Result<(), RepositoryError> {
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM tasks.tasks WHERE company_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(company_id)
    .bind(task_id)
    .fetch_optional(conn)
    .await?;
    locked.map(|_| ()).ok_or_else(|| conflict("tasks"))
}

fn expect_one(affected: u64) -> Result<(), RepositoryError> {
    if affected == 1 {
        Ok(())
    } else {
        Err(conflict("task_steps"))
    }
}

#[async_trait]
impl TaskStepRepository for PgTaskStepRepository {
    async fn of_task(
        &self,
        company_id: Uuid,
        task_id: Uuid,
    ) -> Result<Vec<TaskStep>, RepositoryError> {
        let rows: Vec<TaskStepRow> = sqlx::query_as(
            "SELECT id, company_id, task_id, text, done_by, done_at, created_by, created_at, version
             FROM tasks.task_steps
             WHERE company_id = $1 AND task_id = $2
             ORDER BY position, id",
        )
        .bind(company_id)
        .bind(task_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn add(&self, step: &TaskStep, action: ActionPerformed) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_task(&mut tx, step.company_id(), step.task_id()).await?;
        let (taken, last): (i64, i32) = sqlx::query_as(
            "SELECT count(*), COALESCE(max(position), 0) FROM tasks.task_steps WHERE task_id = $1",
        )
        .bind(step.task_id())
        .fetch_one(&mut *tx)
        .await?;
        if usize::try_from(taken).unwrap_or(usize::MAX) >= MAX_STEPS {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO tasks.task_steps
               (id, company_id, task_id, text, position, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(step.id())
        .bind(step.company_id())
        .bind(step.task_id())
        .bind(step.text())
        .bind(last + 1)
        .bind(step.created_by())
        .bind(step.created_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn update(
        &self,
        step: &TaskStep,
        place: Option<usize>,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_task(&mut tx, step.company_id(), step.task_id()).await?;
        let updated = sqlx::query(
            "UPDATE tasks.task_steps
             SET text = $5, done_by = $6, done_at = $7, version = version + 1
             WHERE company_id = $1 AND task_id = $2 AND id = $3 AND version = $4",
        )
        .bind(step.company_id())
        .bind(step.task_id())
        .bind(step.id())
        .bind(step.version())
        .bind(step.text())
        .bind(step.done().map(|done| done.by))
        .bind(step.done().map(|done| done.at))
        .execute(&mut *tx)
        .await?;
        expect_one(updated.rows_affected())?;
        if let Some(place) = place {
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM tasks.task_steps WHERE task_id = $1 ORDER BY position, id",
            )
            .bind(step.task_id())
            .fetch_all(&mut *tx)
            .await?;
            sqlx::query(
                "UPDATE tasks.task_steps AS step SET position = place.position::integer
                 FROM unnest($2::uuid[]) WITH ORDINALITY AS place (id, position)
                 WHERE step.task_id = $1 AND step.id = place.id",
            )
            .bind(step.task_id())
            .bind(moved(&ids, step.id(), place))
            .execute(&mut *tx)
            .await?;
        }
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        step: &TaskStep,
        action: ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        lock_task(&mut tx, step.company_id(), step.task_id()).await?;
        let removed = sqlx::query(
            "DELETE FROM tasks.task_steps
             WHERE company_id = $1 AND task_id = $2 AND id = $3 AND version = $4",
        )
        .bind(step.company_id())
        .bind(step.task_id())
        .bind(step.id())
        .bind(step.version())
        .execute(&mut *tx)
        .await?;
        expect_one(removed.rows_affected())?;
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
