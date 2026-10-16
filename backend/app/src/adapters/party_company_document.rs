use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyCompanyDocument {
    pool: PgPool,
}

impl PartyCompanyDocument {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl data_export::CompanyDirectory for PartyCompanyDocument {
    async fn document(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError> {
        Ok(party::find_company_document(&self.pool, company_id)
            .await?
            .map(|document| document.as_str().to_string()))
    }
}

#[cfg(test)]
mod tests {
    use data_export::CompanyDirectory;

    use super::*;
    use crate::adapters::testing::{company_of, sign_up};

    #[sqlx::test]
    async fn gives_the_document_without_punctuation_also_of_a_removed_company(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let directory = PartyCompanyDocument::new(pool.clone());
        let before = directory.document(company_id).await.unwrap();
        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();

        let after = directory.document(company_id).await.unwrap();

        assert_eq!(before.as_deref(), Some("11222333000181"));
        assert_eq!(after, before);
        assert_eq!(directory.document(Uuid::now_v7()).await.unwrap(), None);
    }
}
