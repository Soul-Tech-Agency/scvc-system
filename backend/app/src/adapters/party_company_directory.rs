use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Document;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyCompanyDirectory {
    pool: PgPool,
}

impl PartyCompanyDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl inventory::CompanyDirectory for PartyCompanyDirectory {
    async fn documents(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, Document>, UseCaseError> {
        let companies = party::find_companies(&self.pool, ids).await?;
        Ok(companies
            .into_iter()
            .map(|company| (company.id, company.document))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use inventory::CompanyDirectory;

    use super::*;
    use crate::adapters::testing::{company_of, sign_up};

    #[sqlx::test]
    async fn gives_the_document_of_each_company_that_exists(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let matriz = company_of(&pool, ana, "11.222.333/0001-81").await;
        let filial = company_of(&pool, ana, "11.222.333/0002-62").await;
        let directory = PartyCompanyDirectory::new(pool);

        let documents = directory
            .documents(&[matriz, filial, Uuid::now_v7()])
            .await
            .unwrap();

        assert_eq!(documents.len(), 2);
        assert_eq!(documents[&matriz].root(), documents[&filial].root());
    }
}
