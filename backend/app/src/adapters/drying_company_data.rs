use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct DryingCompanyData {
    pool: PgPool,
}

impl DryingCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for DryingCompanyData {
    fn folder(&self) -> &'static str {
        "secagem"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        if page != FIRST_PAGE {
            return Ok(ExportBatch::last(Vec::new()));
        }
        Ok(ExportBatch::last(
            drying::export_company(&self.pool, company_id).await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    #[sqlx::test]
    async fn hands_nothing_for_a_company_without_drying_records(pool: PgPool) {
        drying::migrate(&pool).await.unwrap();
        let source = DryingCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "secagem");
        assert!(batch.entries.is_empty() && !batch.has_more);
    }

    #[sqlx::test]
    async fn hands_only_the_dryers_of_the_company_asked_for_in_its_folder(pool: PgPool) {
        drying::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        for (company, name) in [
            (company_id, "Secador Nosso"),
            (Uuid::now_v7(), "Secador Alheio"),
        ] {
            sqlx::query(
                "INSERT INTO drying.dryers
                   (id, company_id, name, temperature_1_name, temperature_2_name,
                    temperature_3_name, created_at)
                 VALUES ($1, $2, $3, 'Entrada', 'Massa', 'Saída', now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
        }
        let source = DryingCompanyData::new(pool);

        let batch = source.files(company_id, FIRST_PAGE).await.unwrap();
        let later = source.files(company_id, FIRST_PAGE + 1).await.unwrap();

        assert!(
            paths_of(&batch)
                .iter()
                .all(|path| path.starts_with("secagem/"))
        );
        let dryers = text_of(&batch, "secagem/secadores.csv");
        assert!(dryers.contains("Secador Nosso"));
        assert!(!dryers.contains("Secador Alheio"));
        assert!(later.entries.is_empty() && !later.has_more);
    }
}
