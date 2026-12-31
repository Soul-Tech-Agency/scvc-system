use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use super::{PartyCompanyDirectory, PartyOwnerDirectory};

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

    async fn count_rows(&self, company_id: Uuid) -> Result<i64, UseCaseError> {
        Ok(finance::count_export_rows(&self.pool, company_id).await?)
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        let companies = PartyCompanyDirectory::new(self.pool.clone());
        let kind = payroll::CompanyDirectory::kind(&companies, company_id).await?;
        let (mut entries, has_more) =
            finance::export_company_page(&self.pool, company_id, kind, page).await?;
        if page == FIRST_PAGE {
            let owners = PartyOwnerDirectory::new(self.pool.clone());
            entries.extend(finance::export_sharing(&self.pool, &owners, company_id).await?);
        }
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
    use super::*;
    use crate::adapters::testing::{company_of, paths_of, sign_up, statement_of, text_of};

    const SHARED: [&str; 2] = [
        "financeiro/vinculos_de_contas.csv",
        "financeiro/contas_oferecidas.csv",
    ];

    #[sqlx::test]
    async fn hands_the_finance_files_at_once_in_its_folder(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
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
        party::migrate(&pool).await.unwrap();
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
    async fn hands_the_links_and_offers_once_naming_the_other_company(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let grain = company_of(&pool, ana, "11.222.333/0001-81").await;
        let farm = company_of(&pool, ana, "11.222.333/0002-62").await;
        let (name,): (String,) = sqlx::query_as("SELECT name FROM party.companies WHERE id = $1")
            .bind(farm)
            .fetch_one(&pool)
            .await
            .unwrap();
        let link = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.sharing_links
               (id, low_company_id, high_company_id, created_by, created_at)
             VALUES ($1, LEAST($2, $3), GREATEST($2, $3), $4, now())",
        )
        .bind(link)
        .bind(grain)
        .bind(farm)
        .bind(ana)
        .execute(&pool)
        .await
        .unwrap();
        let source = FinanceCompanyData::new(pool);

        let first = source.files(grain, FIRST_PAGE).await.unwrap();
        let second = source.files(grain, FIRST_PAGE + 1).await.unwrap();

        for path in SHARED {
            let times = paths_of(&first).iter().filter(|own| **own == path).count();
            assert_eq!(times, 1, "{path}");
        }
        let links = text_of(&first, SHARED[0]);
        assert_eq!(links.lines().count(), 2, "{links}");
        assert!(links.contains(&format!("{link};{name};")), "{links}");
        assert!(!links.contains(&farm.to_string()), "{links}");
        assert_eq!(text_of(&first, SHARED[1]).lines().count(), 1);
        assert!(second.entries.is_empty() && !second.has_more);
    }

    #[sqlx::test]
    async fn a_company_without_links_gets_the_two_files_with_their_header_only(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let source = FinanceCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        for path in SHARED {
            assert_eq!(text_of(&batch, path).lines().count(), 1, "{path}");
        }
    }

    #[sqlx::test]
    async fn only_a_grain_merchants_withdrawal_speaks_of_a_fee(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let grain = company_of(&pool, ana, "11.222.333/0001-81").await;
        let farm = company_of(&pool, ana, "11.222.333/0002-62").await;
        sqlx::query("UPDATE party.companies SET kind = 'farm' WHERE id = $1")
            .bind(farm)
            .execute(&pool)
            .await
            .unwrap();
        for company in [grain, farm] {
            sqlx::query(
                "INSERT INTO finance.withdrawals
                   (id, company_id, movement_id, producer_id, product_id, quantity, withdrawn_on,
                    status, created_at)
                 VALUES ($1, $2, $3, $4, $5, 1000, '2026-03-05', 'pending', now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await
            .unwrap();
        }
        let source = FinanceCompanyData::new(pool);

        for (company, status) in [(grain, ";Sem taxa;"), (farm, ";Registrada;")] {
            let batch = source.files(company, FIRST_PAGE).await.unwrap();

            let withdrawals = text_of(&batch, "financeiro/retiradas.csv");
            assert!(withdrawals.contains(status), "{withdrawals}");
        }
    }

    #[sqlx::test]
    async fn the_two_finance_sources_together_count_each_row_of_the_company_once(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let keep = chrono::NaiveDate::from_ymd_opt(2031, 1, 1).unwrap();
        for company in [company_id, Uuid::now_v7()] {
            let statement_id = statement_of(&pool, company, month(6), keep).await;
            sqlx::query(
                "INSERT INTO finance.bank_statement_lines
                   (id, company_id, statement_id, position, posted_on, amount, fitid, memo)
                 SELECT gen_random_uuid(), $1, $2, n, DATE '2026-06-05', -100, 'FIT-' || n,
                        'Tarifa'
                 FROM generate_series(1, 3) AS n",
            )
            .bind(company)
            .bind(statement_id)
            .execute(&pool)
            .await
            .unwrap();
        }
        let finance = FinanceCompanyData::new(pool.clone());
        let statements = FinanceStatementsData::new(pool);

        assert_eq!(finance.count_rows(company_id).await.unwrap(), 3);
        assert_eq!(statements.count_rows(company_id).await.unwrap(), 0);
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
        party::migrate(&pool).await.unwrap();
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
