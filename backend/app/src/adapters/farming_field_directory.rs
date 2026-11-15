use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FarmingFieldDirectory {
    pool: PgPool,
}

impl FarmingFieldDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl payroll::FarmingDirectory for FarmingFieldDirectory {
    async fn find_field(
        &self,
        company_id: Uuid,
        field_id: Uuid,
    ) -> Result<Option<payroll::DirectoryField>, UseCaseError> {
        Ok(farming::find_field(&self.pool, company_id, field_id)
            .await?
            .map(|field| payroll::DirectoryField {
                id: field.id,
                name: field.name,
            }))
    }
}

#[cfg(test)]
mod tests {
    use payroll::FarmingDirectory;

    use super::*;

    #[sqlx::test]
    async fn finds_only_a_field_of_the_company(pool: PgPool) {
        farming::migrate(&pool).await.unwrap();
        let (company, id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO farming.fields (id, company_id, name, area_m2, created_at)
             VALUES ($1, $2, 'Talhão 1', 10000, now())",
        )
        .bind(id)
        .bind(company)
        .execute(&pool)
        .await
        .unwrap();
        let directory = FarmingFieldDirectory::new(pool);

        assert_eq!(
            directory.find_field(company, id).await.unwrap(),
            Some(payroll::DirectoryField {
                id,
                name: "Talhão 1".to_string(),
            })
        );
        assert_eq!(
            directory.find_field(Uuid::now_v7(), id).await.unwrap(),
            None
        );
    }
}
