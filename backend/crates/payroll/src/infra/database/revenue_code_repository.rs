use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::application::repositories::traits::revenue_code_repository::{
    CODE_EXISTS, RevenueCodeRepository,
};
use crate::enterprise::entities::revenue_code::RevenueCode;

pub struct PgRevenueCodeRepository {
    pool: PgPool,
}

impl PgRevenueCodeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct CodeRow {
    id: Uuid,
    company_id: Uuid,
    code: String,
    description: String,
    component: String,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl CodeRow {
    fn into_code(self) -> Result<RevenueCode, DomainError> {
        Ok(RevenueCode::restore(
            self.id,
            self.company_id,
            self.code,
            self.description,
            self.component.parse()?,
            self.version,
            self.created_at,
            self.deleted_at,
        ))
    }
}

const SELECT: &str =
    "SELECT id, company_id, code, description, component, version, created_at, deleted_at
FROM payroll.revenue_codes";

#[async_trait]
impl RevenueCodeRepository for PgRevenueCodeRepository {
    async fn list(&self, company_id: Uuid) -> Result<Vec<RevenueCode>, RepositoryError> {
        let rows: Vec<CodeRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE company_id = $1 AND deleted_at IS NULL ORDER BY code"
        )))
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| row.into_code().map_err(corrupt))
            .collect()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<RevenueCode>, RepositoryError> {
        let rows: Vec<CodeRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE company_id = $1 AND id = ANY($2)"
        )))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| row.into_code().map_err(corrupt))
            .collect()
    }

    async fn register(
        &self,
        code: &RevenueCode,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query(
            "INSERT INTO payroll.revenue_codes (id, company_id, code, description, component, version, created_at)
             VALUES ($1, $2, $3, $4, $5, 1, $6)
             ON CONFLICT (company_id, code) WHERE deleted_at IS NULL DO NOTHING",
        )
        .bind(code.id())
        .bind(code.company_id())
        .bind(code.code())
        .bind(code.description())
        .bind(code.component().as_str())
        .bind(code.created_at())
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() == 0 {
            return Err(conflict(CODE_EXISTS));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        code: &RevenueCode,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE payroll.revenue_codes SET description = $4, component = $5, version = version + 1
             WHERE company_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL",
        )
        .bind(code.company_id())
        .bind(code.id())
        .bind(code.version())
        .bind(code.description())
        .bind(code.component().as_str())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict("payroll.revenue_codes"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}
