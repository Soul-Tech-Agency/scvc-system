use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct StaffCompanyData {
    pool: PgPool,
}

impl StaffCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for StaffCompanyData {
    fn folder(&self) -> &'static str {
        "funcionarios"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        if page != FIRST_PAGE {
            return Ok(ExportBatch::last(Vec::new()));
        }
        Ok(ExportBatch::last(
            staff::export_company(&self.pool, company_id).await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    #[sqlx::test]
    async fn hands_nothing_for_a_company_without_employees_and_nothing_on_a_later_page(
        pool: PgPool,
    ) {
        staff::migrate(&pool).await.unwrap();
        let source = StaffCompanyData::new(pool);

        let first = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();
        let second = source.files(Uuid::now_v7(), FIRST_PAGE + 1).await.unwrap();

        assert_eq!(source.folder(), "funcionarios");
        assert!(!first.has_more && !second.has_more);
        assert!(
            paths_of(&first)
                .iter()
                .all(|path| path.starts_with("funcionarios/"))
        );
        assert!(second.entries.is_empty());
    }

    #[sqlx::test]
    async fn hands_only_the_employees_of_the_company_asked_for_in_its_folder(pool: PgPool) {
        staff::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        for (company, job_title) in [
            (company_id, "Operador Nosso"),
            (Uuid::now_v7(), "Operador Alheio"),
        ] {
            sqlx::query(
                "INSERT INTO staff.employees
                   (id, company_id, partner_id, kind, job_title, admitted_on, version, created_at)
                 VALUES ($1, $2, $3, 'registered', $4, '2026-01-01', 1, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(Uuid::now_v7())
            .bind(job_title)
            .execute(&pool)
            .await
            .unwrap();
        }
        let source = StaffCompanyData::new(pool);

        let batch = source.files(company_id, FIRST_PAGE).await.unwrap();

        assert!(!batch.has_more);
        let employees = text_of(&batch, "funcionarios/funcionarios.csv");
        assert!(employees.contains("Operador Nosso"));
        assert!(!employees.contains("Operador Alheio"));
    }
}
