use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::enterprise::entities::provision_opening::ProvisionOpening;
use crate::enterprise::value_objects::competence::Competence;

pub struct PgProvisionOpeningRepository {
    pool: PgPool,
}

impl PgProvisionOpeningRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct OpeningRow {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    kind: String,
    as_of: NaiveDate,
    amount: i64,
    document_id: Option<Uuid>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    superseded_at: Option<DateTime<Utc>>,
}

impl OpeningRow {
    fn into_opening(self) -> Result<ProvisionOpening, DomainError> {
        Ok(ProvisionOpening::restore(
            self.id,
            self.company_id,
            self.employee_id,
            self.kind.parse()?,
            Competence::new("as_of", self.as_of)?,
            self.amount,
            self.document_id,
            self.created_by,
            self.created_at,
            self.superseded_at,
        ))
    }
}

const SELECT: &str =
    "SELECT id, company_id, employee_id, kind, as_of, amount, document_id, created_by,
       created_at, superseded_at
FROM payroll.provision_openings";

#[async_trait]
impl ProvisionOpeningRepository for PgProvisionOpeningRepository {
    async fn list(
        &self,
        company_id: Uuid,
        employee_id: Option<Uuid>,
    ) -> Result<Vec<ProvisionOpening>, RepositoryError> {
        let rows: Vec<OpeningRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE company_id = $1 AND superseded_at IS NULL
               AND ($2::uuid IS NULL OR employee_id = $2)
             ORDER BY employee_id, kind"
        )))
        .bind(company_id)
        .bind(employee_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| row.into_opening().map_err(corrupt))
            .collect()
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProvisionOpening>, RepositoryError> {
        let row: Option<OpeningRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE company_id = $1 AND id = $2"
        )))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| row.into_opening().map_err(corrupt))
            .transpose()
    }

    async fn set(
        &self,
        opening: &ProvisionOpening,
        action: &(dyn for<'x> Fn(Option<&'x ProvisionOpening>) -> ActionPerformed + Send + Sync),
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let previous: Option<OpeningRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE company_id = $1 AND employee_id = $2 AND kind = $3
               AND superseded_at IS NULL FOR UPDATE"
        )))
        .bind(opening.company_id())
        .bind(opening.employee_id())
        .bind(opening.kind().as_str())
        .fetch_optional(&mut *tx)
        .await?;
        let previous = previous
            .map(|row| row.into_opening().map_err(corrupt))
            .transpose()?;
        if let Some(previous) = &previous {
            sqlx::query(
                "UPDATE payroll.provision_openings SET superseded_at = $3
                 WHERE company_id = $1 AND id = $2 AND superseded_at IS NULL",
            )
            .bind(previous.company_id())
            .bind(previous.id())
            .bind(opening.created_at())
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT INTO payroll.provision_openings
               (id, company_id, employee_id, kind, as_of, amount, document_id, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(opening.id())
        .bind(opening.company_id())
        .bind(opening.employee_id())
        .bind(opening.kind().as_str())
        .bind(opening.as_of().first_day())
        .bind(opening.amount())
        .bind(opening.document_id())
        .bind(opening.created_by())
        .bind(opening.created_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, &action(previous.as_ref()), &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::now;

    use super::*;
    use crate::enterprise::value_objects::kinds::OpeningKind;
    use crate::infra::database::testing::{action, migrate};

    fn opening(
        company: Uuid,
        employee: Uuid,
        amount: i64,
        document: Option<Uuid>,
    ) -> ProvisionOpening {
        ProvisionOpening::new(
            company,
            employee,
            OpeningKind::ThirteenthProportional,
            Competence::of(2026, 11).unwrap(),
            amount,
            document,
            Uuid::nil(),
            now(),
        )
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn setting_again_supersedes_and_the_document_must_be_the_company_s(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProvisionOpeningRepository::new(pool.clone());
        let company = Uuid::now_v7();
        let employee = Uuid::now_v7();
        let first = opening(company, employee, 100_000, None);
        let second = opening(company, employee, 120_000, None);

        repository
            .set(&first, &|_| action(first.id()))
            .await
            .unwrap();
        repository
            .set(&second, &|_| action(second.id()))
            .await
            .unwrap();

        assert_eq!(
            repository.list(company, Some(employee)).await.unwrap(),
            [second]
        );
        let total: i64 = sqlx::query_scalar("SELECT count(*) FROM payroll.provision_openings")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(total, 2);
        let foreign = opening(company, employee, 1, Some(Uuid::now_v7()));
        assert!(matches!(
            repository.set(&foreign, &|_| action(foreign.id())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "provision_openings_document_fkey"
        ));
    }
}
