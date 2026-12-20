use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FinanceCompanyData {
    pool: PgPool,
}

impl FinanceCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for FinanceCompanyData {
    fn folder(&self) -> &'static str {
        "financeiro"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        let (entries, has_more) =
            finance::export_company_page(&self.pool, company_id, page).await?;
        Ok(ExportBatch { entries, has_more })
    }
}

pub struct FinanceStatementsData {
    pool: PgPool,
}

impl FinanceStatementsData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for FinanceStatementsData {
    fn folder(&self) -> &'static str {
        "financeiro"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        let (entries, has_more) =
            finance::export_statements_page(&self.pool, company_id, page).await?;
        Ok(ExportBatch { entries, has_more })
    }
}

#[cfg(test)]
mod tests {
    use data_export::FIRST_PAGE;

    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    #[sqlx::test]
    async fn hands_the_finance_files_at_once_in_its_folder(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let source = FinanceCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "financeiro");
        assert!(!batch.has_more);
        assert!(
            paths_of(&batch)
                .iter()
                .all(|path| path.starts_with("financeiro/"))
        );
    }

    #[sqlx::test]
    async fn hands_only_the_company_asked_for_and_nothing_on_a_later_page(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let other_id = Uuid::now_v7();
        for (company, name) in [(company_id, "Conta Nossa"), (other_id, "Conta Alheia")] {
            sqlx::query(
                "INSERT INTO finance.accounts
                   (id, company_id, name, kind, opening_balance, opening_on, created_at)
                 VALUES ($1, $2, $3, 'cash', 0, DATE '2026-09-01', now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
        }
        let source = FinanceCompanyData::new(pool);

        let first = source.files(company_id, FIRST_PAGE).await.unwrap();
        let second = source.files(company_id, FIRST_PAGE + 1).await.unwrap();

        let accounts = text_of(&first, "financeiro/contas.csv");
        assert!(accounts.contains("Conta Nossa") && !accounts.contains("Conta Alheia"));
        let settings = text_of(&first, "financeiro/configuracoes.csv");
        assert!(settings.contains(&company_id.to_string()));
        assert!(!settings.contains(&other_id.to_string()));
        assert!(second.entries.is_empty() && !second.has_more);
    }

    #[sqlx::test]
    async fn the_statement_files_come_in_the_finance_folder_and_end_without_statements(
        pool: PgPool,
    ) {
        finance::migrate(&pool).await.unwrap();
        let source = FinanceStatementsData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "financeiro");
        assert!(batch.entries.is_empty() && !batch.has_more);
    }
}
