use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, RepositoryError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::application::repositories::traits::rubric_repository::{RubricRepository, RubricUsage};
use crate::enterprise::entities::rubric::{Rubric, RubricTerms};

pub struct PgRubricRepository {
    pool: PgPool,
}

impl PgRubricRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct RubricRow {
    id: Uuid,
    company_id: Uuid,
    code: String,
    description: String,
    nature: String,
    in_inss_base: bool,
    in_fgts_base: bool,
    in_irrf_base: bool,
    management_category: String,
    in_provision_average: bool,
    active: bool,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct UsageRow {
    #[sqlx(flatten)]
    rubric: RubricRow,
    usage_count: i64,
}

impl RubricRow {
    fn into_rubric(self) -> Result<Rubric, DomainError> {
        Ok(Rubric::restore(
            self.id,
            self.company_id,
            self.code,
            RubricTerms {
                description: self.description,
                nature: self.nature.parse()?,
                in_inss_base: self.in_inss_base,
                in_fgts_base: self.in_fgts_base,
                in_irrf_base: self.in_irrf_base,
                category: self.management_category.parse()?,
                in_provision_average: Some(self.in_provision_average),
            },
            self.active,
            self.version,
            self.created_at,
            self.deleted_at,
        ))
    }
}

const COLUMNS: &str = "r.id, r.company_id, r.code, r.description, r.nature, r.in_inss_base,
       r.in_fgts_base, r.in_irrf_base, r.management_category, r.in_provision_average, r.active,
       r.version, r.created_at, r.deleted_at";

pub(super) async fn insert_many(
    conn: &mut PgConnection,
    company_id: Uuid,
    rubrics: &[Rubric],
) -> Result<u64, RepositoryError> {
    let ids: Vec<Uuid> = rubrics.iter().map(Rubric::id).collect();
    let codes: Vec<&str> = rubrics.iter().map(Rubric::code).collect();
    let descriptions: Vec<&str> = rubrics.iter().map(Rubric::description).collect();
    let natures: Vec<&str> = rubrics
        .iter()
        .map(|rubric| rubric.nature().as_str())
        .collect();
    let inss: Vec<bool> = rubrics.iter().map(Rubric::in_inss_base).collect();
    let fgts: Vec<bool> = rubrics.iter().map(Rubric::in_fgts_base).collect();
    let irrf: Vec<bool> = rubrics.iter().map(Rubric::in_irrf_base).collect();
    let categories: Vec<&str> = rubrics
        .iter()
        .map(|rubric| rubric.category().as_str())
        .collect();
    let averaged: Vec<bool> = rubrics.iter().map(Rubric::in_provision_average).collect();
    let active: Vec<bool> = rubrics.iter().map(Rubric::active).collect();
    let created: Vec<DateTime<Utc>> = rubrics.iter().map(Rubric::created_at).collect();
    let inserted = sqlx::query(
        "INSERT INTO payroll.rubrics
           (id, company_id, code, description, nature, in_inss_base, in_fgts_base, in_irrf_base,
            management_category, in_provision_average, active, version, created_at)
         SELECT id, $1, code, description, nature, inss, fgts, irrf, category, averaged, active, 1,
                created_at
         FROM unnest($2::uuid[], $3::text[], $4::text[], $5::text[], $6::bool[], $7::bool[],
                     $8::bool[], $9::text[], $10::bool[], $11::bool[], $12::timestamptz[])
           AS seeds (id, code, description, nature, inss, fgts, irrf, category, averaged, active,
                     created_at)
         ON CONFLICT (company_id, code) WHERE deleted_at IS NULL DO NOTHING",
    )
    .bind(company_id)
    .bind(&ids)
    .bind(&codes)
    .bind(&descriptions)
    .bind(&natures)
    .bind(&inss)
    .bind(&fgts)
    .bind(&irrf)
    .bind(&categories)
    .bind(&averaged)
    .bind(&active)
    .bind(&created)
    .execute(&mut *conn)
    .await?;
    Ok(inserted.rows_affected())
}

#[async_trait]
impl RubricRepository for PgRubricRepository {
    async fn list(&self, company_id: Uuid) -> Result<Vec<RubricUsage>, RepositoryError> {
        let rows: Vec<UsageRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS},
                    (SELECT count(*) FROM payroll.run_rubric_lines l
                     WHERE l.company_id = r.company_id AND l.rubric_id = r.id) AS usage_count
             FROM payroll.rubrics r
             WHERE r.company_id = $1 AND r.deleted_at IS NULL
             ORDER BY r.code"
        )))
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(RubricUsage {
                    usage_count: row.usage_count,
                    rubric: row.rubric.into_rubric().map_err(corrupt)?,
                })
            })
            .collect()
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Rubric>, RepositoryError> {
        Ok(self.find_many(company_id, &[id]).await?.pop())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Rubric>, RepositoryError> {
        let rows: Vec<RubricRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM payroll.rubrics r
             WHERE r.company_id = $1 AND r.id = ANY($2) AND r.deleted_at IS NULL"
        )))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| row.into_rubric().map_err(corrupt))
            .collect()
    }

    async fn register(
        &self,
        rubric: &Rubric,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if insert_many(&mut tx, rubric.company_id(), std::slice::from_ref(rubric)).await? == 0 {
            return Err(conflict("rubrics_code_key"));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(&self, rubric: &Rubric, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE payroll.rubrics
             SET description = $4, nature = $5, in_inss_base = $6, in_fgts_base = $7,
                 in_irrf_base = $8, management_category = $9, in_provision_average = $10,
                 active = $11, version = version + 1
             WHERE company_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL",
        )
        .bind(rubric.company_id())
        .bind(rubric.id())
        .bind(rubric.version())
        .bind(rubric.description())
        .bind(rubric.nature().as_str())
        .bind(rubric.in_inss_base())
        .bind(rubric.in_fgts_base())
        .bind(rubric.in_irrf_base())
        .bind(rubric.category().as_str())
        .bind(rubric.in_provision_average())
        .bind(rubric.active())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(conflict("payroll.rubrics"));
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
    use crate::enterprise::entities::rubric::farm_october_2026;
    use crate::infra::database::testing::{action, migrate};

    #[sqlx::test(migrations = false)]
    async fn registers_lists_and_saves_with_the_version(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgRubricRepository::new(pool.clone());
        let company = Uuid::now_v7();
        let catalog = farm_october_2026(company, now());
        for rubric in &catalog {
            repository
                .register(rubric, &action(rubric.id()))
                .await
                .unwrap();
        }
        let mut gratificacao = catalog
            .iter()
            .find(|rubric| rubric.code() == "512")
            .unwrap()
            .clone();

        assert!(matches!(
            repository.register(&gratificacao.clone(), &action(Uuid::now_v7())).await,
            Err(RepositoryError::Conflict(constraint)) if constraint == "rubrics_code_key"
        ));
        let listed = repository.list(company).await.unwrap();
        assert_eq!(listed.len(), 11);
        assert_eq!(listed[0].rubric.code(), "150");
        assert_eq!(
            repository.find(company, gratificacao.id()).await.unwrap(),
            Some(gratificacao.clone())
        );
        assert_eq!(
            repository
                .find(Uuid::now_v7(), gratificacao.id())
                .await
                .unwrap(),
            None
        );

        gratificacao.set_active(false).unwrap();
        repository
            .save(&gratificacao, &action(gratificacao.id()))
            .await
            .unwrap();
        assert!(
            repository
                .save(&gratificacao, &action(gratificacao.id()))
                .await
                .is_err()
        );
        let stored = repository
            .find(company, gratificacao.id())
            .await
            .unwrap()
            .unwrap();
        assert!(!stored.active());
        assert_eq!(stored.version(), 2);
    }
}
