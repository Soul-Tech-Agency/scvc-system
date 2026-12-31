use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::value_objects::cost_center_name::CostCenterName;

pub struct PgCostCenterRepository {
    pool: PgPool,
}

impl PgCostCenterRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct CostCenterRow {
    id: Uuid,
    company_id: Uuid,
    kind: String,
    name: String,
    name_key: String,
    field_id: Option<Uuid>,
    system_key: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl CostCenterRow {
    fn into_cost_center(self) -> Result<CostCenter, DomainError> {
        Ok(CostCenter::restore(
            self.id,
            self.company_id,
            self.kind.parse()?,
            CostCenterName::restore(self.name, self.name_key),
            self.field_id,
            self.system_key.as_deref().map(str::parse).transpose()?,
            self.version,
            self.created_at,
            self.deleted_at,
        ))
    }
}

const SELECT: &str = "SELECT id, company_id, kind, name, name_key, field_id, system_key, version,
       created_at, deleted_at
FROM payroll.cost_centers";

pub(super) async fn insert(
    conn: &mut PgConnection,
    cost_center: &CostCenter,
    on_conflict: &str,
) -> Result<u64, RepositoryError> {
    let inserted = sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO payroll.cost_centers
           (id, company_id, kind, name, name_key, field_id, system_key, version, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) {on_conflict}"
    )))
    .bind(cost_center.id())
    .bind(cost_center.company_id())
    .bind(cost_center.kind().as_str())
    .bind(cost_center.name().as_str())
    .bind(cost_center.name().key_str())
    .bind(cost_center.field_id())
    .bind(cost_center.system_key().map(|key| key.as_str()))
    .bind(cost_center.version())
    .bind(cost_center.created_at())
    .execute(&mut *conn)
    .await?;
    Ok(inserted.rows_affected())
}

#[async_trait]
impl CostCenterRepository for PgCostCenterRepository {
    async fn list(&self, company_id: Uuid) -> Result<Vec<CostCenter>, RepositoryError> {
        let rows: Vec<CostCenterRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE company_id = $1 AND deleted_at IS NULL ORDER BY name_key, id"
        )))
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| row.into_cost_center().map_err(corrupt))
            .collect()
    }

    async fn list_with_removed(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<CostCenter>, RepositoryError> {
        let rows: Vec<CostCenterRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE company_id = $1 ORDER BY name_key, id"
        )))
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| row.into_cost_center().map_err(corrupt))
            .collect()
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CostCenter>, RepositoryError> {
        let row: Option<CostCenterRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
        )))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| row.into_cost_center().map_err(corrupt))
            .transpose()
    }

    async fn register(
        &self,
        cost_center: &CostCenter,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        insert(&mut tx, cost_center, "").await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn in_use_from(
        &self,
        company_id: Uuid,
        id: Uuid,
        at: DateTime<Utc>,
        employee_ids: &[Uuid],
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM payroll.allocation_shares s
               JOIN payroll.allocations a ON a.company_id = s.company_id AND a.id = s.allocation_id
               WHERE s.company_id = $1 AND s.cost_center_id = $2 AND a.superseded_at IS NULL
                 AND a.employee_id = ANY($4)
                 AND (a.valid_from >= date_trunc('month', ($3 AT TIME ZONE 'America/Sao_Paulo'))::date
                      OR (a.scope = 'default' AND NOT EXISTS (
                            SELECT 1 FROM payroll.allocations later
                            WHERE later.company_id = a.company_id AND later.employee_id = a.employee_id
                              AND later.scope = 'default' AND later.superseded_at IS NULL
                              AND later.valid_from > a.valid_from))))",
        )
        .bind(company_id)
        .bind(id)
        .bind(at)
        .bind(employee_ids)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn remove(
        &self,
        cost_center: &CostCenter,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE payroll.cost_centers SET deleted_at = $4, version = version + 1
             WHERE company_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL
               AND system_key IS NULL",
        )
        .bind(cost_center.company_id())
        .bind(cost_center.id())
        .bind(cost_center.version())
        .bind(cost_center.deleted_at())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict("payroll.cost_centers"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        cost_center: &CostCenter,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE payroll.cost_centers SET name = $4, name_key = $5, version = version + 1
             WHERE company_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL",
        )
        .bind(cost_center.company_id())
        .bind(cost_center.id())
        .bind(cost_center.version())
        .bind(cost_center.name().as_str())
        .bind(cost_center.name().key_str())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict("payroll.cost_centers"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::now;

    use super::*;
    use crate::enterprise::value_objects::kinds::CostCenterKind;
    use crate::infra::database::testing::{action, migrate};

    #[sqlx::test(migrations = false)]
    async fn the_normalized_name_is_unique_per_company(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCostCenterRepository::new(pool.clone());
        let company = Uuid::now_v7();
        let silo = CostCenter::new(company, CostCenterKind::Silo, "Silo 3", None, now()).unwrap();
        repository
            .register(&silo, &action(silo.id()))
            .await
            .unwrap();
        let twin =
            CostCenter::new(company, CostCenterKind::Machine, " SÍLO  3", None, now()).unwrap();

        assert!(matches!(
            repository.register(&twin, &action(twin.id())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "cost_centers_name_key"
        ));
        let elsewhere =
            CostCenter::new(Uuid::now_v7(), CostCenterKind::Silo, "Silo 3", None, now()).unwrap();
        repository
            .register(&elsewhere, &action(elsewhere.id()))
            .await
            .unwrap();
        assert_eq!(
            repository.find(company, silo.id()).await.unwrap(),
            Some(silo.clone())
        );
        assert_eq!(
            repository.find(company, elsewhere.id()).await.unwrap(),
            None
        );

        let mut renamed = silo.clone();
        renamed.rename("Silo pulmão").unwrap();
        repository
            .save(&renamed, &action(renamed.id()))
            .await
            .unwrap();
        assert!(
            repository
                .save(&renamed, &action(renamed.id()))
                .await
                .is_err()
        );
        let listed = repository.list(company).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name().key_str(), "silo pulmao");
        assert_eq!(listed[0].version(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_field_is_one_center_and_the_key_must_be_normalized(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgCostCenterRepository::new(pool.clone());
        let company = Uuid::now_v7();
        let field = Uuid::now_v7();
        let first = CostCenter::new(
            company,
            CostCenterKind::Field,
            "Talhão 1",
            Some(field),
            now(),
        )
        .unwrap();
        repository
            .register(&first, &action(first.id()))
            .await
            .unwrap();
        let again = CostCenter::new(
            company,
            CostCenterKind::Field,
            "Talhão Um",
            Some(field),
            now(),
        )
        .unwrap();

        assert!(matches!(
            repository.register(&again, &action(again.id())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "cost_centers_field_key"
        ));
        let raw = sqlx::query(
            "INSERT INTO payroll.cost_centers (id, company_id, kind, name, name_key, version, created_at)
             VALUES ($1, $2, 'silo', 'Silo', 'Silo', 1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company)
        .execute(&pool)
        .await
        .unwrap_err();
        assert_eq!(
            raw.as_database_error().unwrap().constraint(),
            Some("cost_centers_name_key_check")
        );
    }
}
