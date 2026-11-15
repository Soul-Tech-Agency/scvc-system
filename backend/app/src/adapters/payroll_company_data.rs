use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PayrollCompanyData {
    pool: PgPool,
}

impl PayrollCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for PayrollCompanyData {
    fn folder(&self) -> &'static str {
        "folha"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        if page != FIRST_PAGE {
            return Ok(ExportBatch::last(Vec::new()));
        }
        Ok(ExportBatch::last(
            payroll::export_company(&self.pool, company_id).await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    #[sqlx::test]
    async fn hands_nothing_for_a_company_without_payroll_records(pool: PgPool) {
        payroll::migrate(&pool).await.unwrap();
        let source = PayrollCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "folha");
        assert!(batch.entries.is_empty() && !batch.has_more);
    }

    #[sqlx::test]
    async fn hands_only_the_rubrics_of_the_company_asked_for_in_its_folder(pool: PgPool) {
        payroll::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        for (company, description) in [
            (company_id, "Salário nosso"),
            (Uuid::now_v7(), "Salário alheio"),
        ] {
            sqlx::query(
                "INSERT INTO payroll.rubrics (id, company_id, code, description, nature, in_inss_base,
                                              in_fgts_base, in_irrf_base, management_category,
                                              in_provision_average, version, created_at)
                 VALUES ($1, $2, '001', $3, 'earning', true, true, true, 'salary', true, 1, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(description)
            .execute(&pool)
            .await
            .unwrap();
        }
        let source = PayrollCompanyData::new(pool);

        let batch = source.files(company_id, FIRST_PAGE).await.unwrap();
        let later = source.files(company_id, FIRST_PAGE + 1).await.unwrap();

        assert!(
            paths_of(&batch)
                .iter()
                .all(|path| path.starts_with("folha/"))
        );
        let rubrics = text_of(&batch, "folha/rubricas.csv");
        assert!(rubrics.contains("Salário nosso") && rubrics.contains("Provento"));
        assert!(!rubrics.contains("Salário alheio"));
        assert!(later.entries.is_empty() && !later.has_more);
    }
}
