use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct ProcurementCompanyData {
    pool: PgPool,
}

impl ProcurementCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for ProcurementCompanyData {
    fn folder(&self) -> &'static str {
        "compras_internas"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        if page != FIRST_PAGE {
            return Ok(ExportBatch::last(Vec::new()));
        }
        Ok(ExportBatch::last(
            procurement::export_company(&self.pool, company_id).await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    #[sqlx::test]
    async fn hands_only_the_setting_of_the_company_asked_for_in_its_folder(pool: PgPool) {
        procurement::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let other_company = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO procurement.settings (company_id, approval_required) VALUES ($1, true)",
        )
        .bind(other_company)
        .execute(&pool)
        .await
        .unwrap();
        let source = ProcurementCompanyData::new(pool);

        let ours = source.files(company_id, FIRST_PAGE).await.unwrap();
        let theirs = source.files(other_company, FIRST_PAGE).await.unwrap();
        let later = source.files(company_id, FIRST_PAGE + 1).await.unwrap();

        assert_eq!(source.folder(), "compras_internas");
        assert!(
            paths_of(&ours)
                .iter()
                .all(|path| path.starts_with("compras_internas/"))
        );
        assert!(text_of(&ours, "compras_internas/configuracoes.csv").ends_with("\r\nNão\r\n"));
        assert!(text_of(&theirs, "compras_internas/configuracoes.csv").ends_with("\r\nSim\r\n"));
        assert!(later.entries.is_empty() && !later.has_more);
    }
}
