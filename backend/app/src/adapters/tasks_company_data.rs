use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct TasksCompanyData {
    pool: PgPool,
}

impl TasksCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for TasksCompanyData {
    fn folder(&self) -> &'static str {
        "tarefas"
    }

    async fn count_rows(&self, company_id: Uuid) -> Result<i64, UseCaseError> {
        Ok(tasks::count_export_rows(&self.pool, company_id).await?)
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        let (entries, has_more) = tasks::export_company_page(&self.pool, company_id, page).await?;
        Ok(ExportBatch { entries, has_more })
    }
}

#[cfg(test)]
mod tests {
    use data_export::FIRST_PAGE;

    use super::*;
    use crate::adapters::testing::{paths_of, text_of};

    #[sqlx::test]
    async fn hands_nothing_for_a_company_without_areas(pool: PgPool) {
        tasks::migrate(&pool).await.unwrap();
        let source = TasksCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "tarefas");
        assert!(!batch.has_more);
        assert!(paths_of(&batch).is_empty());
    }

    #[sqlx::test]
    async fn hands_only_the_areas_of_the_company_asked_for_in_its_folder(pool: PgPool) {
        tasks::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        for (company, name) in [
            (company_id, "Barracão Nosso"),
            (Uuid::now_v7(), "Barracão Alheio"),
        ] {
            sqlx::query(
                "INSERT INTO tasks.areas (id, company_id, name, created_at) VALUES ($1, $2, $3, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
        }
        let source = TasksCompanyData::new(pool);

        let batch = source.files(company_id, FIRST_PAGE).await.unwrap();

        assert!(!batch.has_more);
        assert!(
            paths_of(&batch)
                .iter()
                .all(|path| path.starts_with("tarefas/"))
        );
        let areas = text_of(&batch, "tarefas/areas.csv");
        assert!(areas.contains("Barracão Nosso"));
        assert!(!areas.contains("Barracão Alheio"));
    }
}
