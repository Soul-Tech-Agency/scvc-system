use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{DomainError, RepositoryError, contention, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::statement_retention_repository::{
    PurgedStatement, StatementPurgeAction, StatementRetentionRepository,
};

pub struct PgStatementRetentionRepository {
    pool: PgPool,
}

impl PgStatementRetentionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct DeletedRow {
    id: Uuid,
    company_id: Uuid,
    account_id: Uuid,
    month: NaiveDate,
    file_id: Uuid,
    retain_until: NaiveDate,
    line_count: i64,
}

fn missing_file() -> RepositoryError {
    corrupt(DomainError::Invalid {
        field: "file_id",
        message: "O arquivo do extrato não foi encontrado.".to_string(),
    })
}

#[async_trait]
impl StatementRetentionRepository for PgStatementRetentionRepository {
    async fn purge_expired(
        &self,
        today: NaiveDate,
        limit: usize,
        action: &StatementPurgeAction<'_>,
    ) -> Result<Vec<PurgedStatement>, RepositoryError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let locked: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM finance.bank_statements
             WHERE retain_until < $1
             ORDER BY retain_until, id
             LIMIT $2
             FOR UPDATE SKIP LOCKED",
        )
        .bind(today)
        .bind(limit)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| contention(error.into()))?;
        if locked.is_empty() {
            tx.commit().await?;
            return Ok(Vec::new());
        }
        let mut deleted: Vec<DeletedRow> = sqlx::query_as(
            "WITH counted AS (
               SELECT s.id,
                      (SELECT count(*) FROM finance.bank_statement_lines l
                       WHERE l.company_id = s.company_id AND l.statement_id = s.id) AS line_count
               FROM finance.bank_statements s
               WHERE s.id = ANY($1)
             )
             DELETE FROM finance.bank_statements s
             USING counted c
             WHERE s.id = c.id
             RETURNING s.id, s.company_id, s.account_id, s.month, s.file_id, s.retain_until,
                       c.line_count",
        )
        .bind(&locked)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| contention(error.into()))?;
        if deleted.is_empty() {
            tx.commit().await?;
            return Ok(Vec::new());
        }
        deleted.sort_by_key(|row| (row.retain_until, row.id));
        let companies: Vec<Uuid> = deleted.iter().map(|row| row.company_id).collect();
        let files: Vec<Uuid> = deleted.iter().map(|row| row.file_id).collect();
        let hashes: HashMap<Uuid, Vec<u8>> = sqlx::query_as::<_, (Uuid, Vec<u8>)>(
            "DELETE FROM finance.bank_statement_files f
             USING unnest($1::uuid[], $2::uuid[]) AS gone (company_id, file_id)
             WHERE f.company_id = gone.company_id AND f.id = gone.file_id
             RETURNING f.id, f.sha256",
        )
        .bind(&companies)
        .bind(&files)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| contention(error.into()))?
        .into_iter()
        .collect();
        let mut purged = Vec::with_capacity(deleted.len());
        for row in deleted {
            let sha256 = hashes.get(&row.file_id).cloned().ok_or_else(missing_file)?;
            let statement = PurgedStatement {
                id: row.id,
                company_id: row.company_id,
                account_id: row.account_id,
                month: row.month,
                sha256,
                line_count: usize::try_from(row.line_count).unwrap_or_default(),
                retain_until: row.retain_until,
            };
            outbox::enqueue(&mut tx, &action(&statement), &[]).await?;
            purged.push(statement);
        }
        tx.commit().await?;
        Ok(purged)
    }
}

#[cfg(test)]
mod tests;
