use std::sync::Arc;

use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch};
use printable_forms::MemberNames;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use super::PartyMemberDirectory;

pub struct PrintableFormsCompanyData {
    pool: PgPool,
    members: Arc<dyn MemberNames>,
}

impl PrintableFormsCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self {
            members: Arc::new(PartyMemberDirectory::new(pool.clone())),
            pool,
        }
    }
}

#[async_trait]
impl CompanyDataSource for PrintableFormsCompanyData {
    fn folder(&self) -> &'static str {
        "formularios"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        let (entries, has_more) = printable_forms::export_company_page(
            &self.pool,
            self.members.as_ref(),
            company_id,
            page,
        )
        .await?;
        Ok(ExportBatch { entries, has_more })
    }
}

#[cfg(test)]
mod tests {
    use data_export::FIRST_PAGE;

    use super::*;
    use crate::adapters::testing::paths_of;

    #[sqlx::test]
    async fn hands_the_issued_forms_table_in_its_folder_for_a_company_without_documents(
        pool: PgPool,
    ) {
        party::migrate(&pool).await.unwrap();
        printable_forms::migrate(&pool).await.unwrap();
        let source = PrintableFormsCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "formularios");
        assert!(!batch.has_more);
        assert!(paths_of(&batch).contains(&"formularios/emitidos.csv".to_string()));
        assert!(
            paths_of(&batch)
                .iter()
                .all(|path| path.starts_with("formularios/"))
        );
    }
}
