use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FarmingCompanyData {
    pool: PgPool,
}

impl FarmingCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for FarmingCompanyData {
    fn folder(&self) -> &'static str {
        "lavoura"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        if page != FIRST_PAGE {
            return Ok(ExportBatch::last(Vec::new()));
        }
        Ok(ExportBatch::last(
            farming::export_company(&self.pool, company_id).await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    #[sqlx::test]
    async fn hands_nothing_for_a_company_without_farming_records(pool: PgPool) {
        farming::migrate(&pool).await.unwrap();
        let source = FarmingCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "lavoura");
        assert!(batch.entries.is_empty() && !batch.has_more);
    }

    #[sqlx::test]
    async fn hands_only_the_properties_of_the_company_asked_for_in_its_folder(pool: PgPool) {
        farming::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        for (company, name) in [
            (company_id, "Fazenda Nossa"),
            (Uuid::now_v7(), "Fazenda Alheia"),
        ] {
            sqlx::query(
                "INSERT INTO farming.properties (id, company_id, name, created_at)
                 VALUES ($1, $2, $3, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
        }
        let source = FarmingCompanyData::new(pool);

        let batch = source.files(company_id, FIRST_PAGE).await.unwrap();
        let later = source.files(company_id, FIRST_PAGE + 1).await.unwrap();

        assert!(
            paths_of(&batch)
                .iter()
                .all(|path| path.starts_with("lavoura/"))
        );
        let properties = text_of(&batch, "lavoura/propriedades.csv");
        assert!(properties.contains("Fazenda Nossa"));
        assert!(!properties.contains("Fazenda Alheia"));
        assert!(later.entries.is_empty() && !later.has_more);
    }
}
