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
    use crate::adapters::testing::{paths_of, statement_of, text_of};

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

    #[sqlx::test]
    async fn the_two_finance_sources_together_give_unique_paths_all_in_the_finance_folder(
        pool: PgPool,
    ) {
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let other_id = Uuid::now_v7();
        let keep = chrono::NaiveDate::from_ymd_opt(2031, 1, 1).unwrap();
        let first = statement_of(&pool, company_id, month(6), keep).await;
        let second = statement_of(&pool, company_id, month(7), keep).await;
        let alien = statement_of(&pool, other_id, month(6), keep).await;
        let finance = FinanceCompanyData::new(pool.clone());
        let statements = FinanceStatementsData::new(pool);
        let mut paths: Vec<String> = Vec::new();

        let mut page = FIRST_PAGE;
        loop {
            let batch = finance.files(company_id, page).await.unwrap();
            paths.extend(paths_of(&batch));
            if !batch.has_more {
                break;
            }
            page += 1;
        }
        let mut page = FIRST_PAGE;
        loop {
            let batch = statements.files(company_id, page).await.unwrap();
            assert!(batch.entries.len() <= 1);
            paths.extend(paths_of(&batch));
            if !batch.has_more {
                break;
            }
            page += 1;
        }

        assert!(paths.iter().all(|path| path.starts_with("financeiro/")));
        let unique: std::collections::HashSet<String> =
            paths.iter().map(|path| path.to_lowercase()).collect();
        assert_eq!(unique.len(), paths.len(), "{paths:?}");
        let mut files = [first, second].map(|id| format!("financeiro/extratos/{id}.ofx"));
        files.sort();
        let found: Vec<&String> = paths.iter().filter(|path| path.ends_with(".ofx")).collect();
        assert_eq!(found, files.iter().collect::<Vec<_>>());
        assert!(paths.contains(&"financeiro/extratos.csv".to_string()));
        assert!(paths.contains(&"financeiro/fechamentos_das_contas.csv".to_string()));
        assert!(!paths.iter().any(|path| path.contains(&alien.to_string())));
    }

    fn month(number: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(2026, number, 1).unwrap()
    }
}
