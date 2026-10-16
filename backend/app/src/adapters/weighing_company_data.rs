use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct WeighingCompanyData {
    pool: PgPool,
}

impl WeighingCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for WeighingCompanyData {
    fn folder(&self) -> &'static str {
        "balanca"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        if page != FIRST_PAGE {
            return Ok(ExportBatch::last(Vec::new()));
        }
        Ok(ExportBatch::last(
            weighing::export_company(&self.pool, company_id).await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    #[sqlx::test]
    async fn hands_nothing_for_a_company_without_scales(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let source = WeighingCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "balanca");
        assert!(!batch.has_more);
        assert!(paths_of(&batch).is_empty());
    }

    #[sqlx::test]
    async fn hands_the_scale_files_in_its_folder(pool: PgPool) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ($1, $2, 'Matriz', $3, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        let source = WeighingCompanyData::new(pool);

        let batch = source.files(company_id, FIRST_PAGE).await.unwrap();

        assert!(!batch.has_more);
        assert!(paths_of(&batch).contains(&"balanca/balancas.csv".to_string()));
        assert!(
            paths_of(&batch)
                .iter()
                .all(|path| path.starts_with("balanca/"))
        );
    }

    #[sqlx::test]
    async fn hands_only_the_scales_of_the_company_asked_for_and_nothing_on_a_later_page(
        pool: PgPool,
    ) {
        weighing::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        for (company, name) in [
            (company_id, "Balança Nossa"),
            (Uuid::now_v7(), "Balança Alheia"),
        ] {
            sqlx::query(
                "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
                 VALUES ($1, $2, $3, $4, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(name)
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await
            .unwrap();
        }
        let source = WeighingCompanyData::new(pool);

        let first = source.files(company_id, FIRST_PAGE).await.unwrap();
        let second = source.files(company_id, FIRST_PAGE + 1).await.unwrap();

        let scales = text_of(&first, "balanca/balancas.csv");
        assert!(scales.contains("Balança Nossa"));
        assert!(!scales.contains("Balança Alheia"));
        assert!(second.entries.is_empty() && !second.has_more);
    }
}
