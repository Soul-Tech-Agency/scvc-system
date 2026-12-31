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

    async fn documents_of(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, Document>, UseCaseError> {
        let companies = party::find_companies(&self.pool, ids).await?;
        Ok(companies
            .into_iter()
            .map(|company| (company.id, company.document))
            .collect())
    }
}

#[async_trait]
impl inventory::CompanyDirectory for PartyCompanyDirectory {
    async fn documents(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, Document>, UseCaseError> {
        self.documents_of(ids).await
    }

    async fn name(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError> {
        Ok(party::find_companies(&self.pool, &[company_id])
            .await?
            .into_iter()
            .find(|company| company.id == company_id)
            .map(|company| company.name))
    }

    async fn kind(
        &self,
        company_id: Uuid,
    ) -> Result<Option<shared_kernel::value_objects::CompanyKind>, UseCaseError> {
        payroll::CompanyDirectory::kind(self, company_id).await
    }

    async fn names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(party::find_companies(&self.pool, ids)
            .await?
            .into_iter()
            .map(|company| (company.id, company.name))
            .collect())
    }
}

#[async_trait]
impl fiscal::CompanyDirectory for PartyCompanyDirectory {
    async fn documents(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, Document>, UseCaseError> {
        self.documents_of(ids).await
    }
}

#[async_trait]
impl staff::CompanyDirectory for PartyCompanyDirectory {
    async fn find(
        &self,
        company_id: Uuid,
    ) -> Result<Option<staff::DirectoryCompany>, UseCaseError> {
        Ok(party::find_companies(&self.pool, &[company_id])
            .await?
            .into_iter()
            .find(|company| company.id == company_id)
            .map(|company| staff::DirectoryCompany {
                name: company.name,
                document: company.document.as_str().to_string(),
            }))
    }
}

#[async_trait]
impl tasks::CompanyDirectory for PartyCompanyDirectory {
    async fn name(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError> {
        inventory::CompanyDirectory::name(self, company_id).await
    }
}

#[async_trait]
impl payroll::CompanyDirectory for PartyCompanyDirectory {
    async fn kind(
        &self,
        company_id: Uuid,
    ) -> Result<Option<shared_kernel::value_objects::CompanyKind>, UseCaseError> {
        Ok(party::find_companies(&self.pool, &[company_id])
            .await?
            .into_iter()
            .find(|company| company.id == company_id)
            .map(|company| company.kind))
    }
}

#[async_trait]
impl printable_forms::CompanyDirectory for PartyCompanyDirectory {
    async fn kind(
        &self,
        company_id: Uuid,
    ) -> Result<Option<shared_kernel::value_objects::CompanyKind>, UseCaseError> {
        payroll::CompanyDirectory::kind(self, company_id).await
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

    #[sqlx::test]
    async fn inventory_gets_the_names_of_the_companies_not_removed(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let matriz = company_of(&pool, ana, "11.222.333/0001-81").await;
        let removed = company_of(&pool, ana, "11.222.333/0002-62").await;
        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        let directory = PartyCompanyDirectory::new(pool);

        let names = directory.names(&[matriz, removed]).await.unwrap();

        assert_eq!(names, HashMap::from([(matriz, "Cerealista".to_string())]));
    }

    #[sqlx::test]
    async fn fiscal_gets_the_documents_of_the_companies_not_removed(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let matriz = company_of(&pool, ana, "11.222.333/0001-81").await;
        let removed = company_of(&pool, ana, "11.222.333/0002-62").await;
        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        let directory = PartyCompanyDirectory::new(pool);

        let documents = fiscal::CompanyDirectory::documents(&directory, &[matriz, removed])
            .await
            .unwrap();

        assert_eq!(documents.len(), 1);
        assert_eq!(documents[&matriz].as_str(), "11222333000181");
    }

    #[sqlx::test]
    async fn payroll_gets_the_kind_of_the_company_it_asks_for(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let matriz = company_of(&pool, ana, "11.222.333/0001-81").await;
        let directory = PartyCompanyDirectory::new(pool);

        assert!(
            payroll::CompanyDirectory::kind(&directory, matriz)
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(
            payroll::CompanyDirectory::kind(&directory, Uuid::now_v7())
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test]
    async fn staff_gets_only_the_company_it_asks_for(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let matriz = company_of(&pool, ana, "11.222.333/0001-81").await;
        company_of(&pool, ana, "11.444.777/0001-61").await;
        let directory = PartyCompanyDirectory::new(pool);

        assert_eq!(
            staff::CompanyDirectory::find(&directory, matriz)
                .await
                .unwrap(),
            Some(staff::DirectoryCompany {
                name: "Cerealista".to_string(),
                document: "11222333000181".to_string(),
            })
        );
        assert_eq!(
            staff::CompanyDirectory::find(&directory, Uuid::now_v7())
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test]
    async fn inventory_gets_the_name_of_the_company_it_asks_for_while_not_removed(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let removed = company_of(&pool, ana, "11.444.777/0001-61").await;
        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        let directory = PartyCompanyDirectory::new(pool);

        assert_eq!(
            directory.name(company_id).await.unwrap().as_deref(),
            Some("Cerealista")
        );
        assert_eq!(directory.name(removed).await.unwrap(), None);
    }

    #[sqlx::test]
    async fn tasks_gets_the_name_of_the_company_not_removed(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let directory = PartyCompanyDirectory::new(pool.clone());

        let name = tasks::CompanyDirectory::name(&directory, company_id).await;
        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();
        let removed = tasks::CompanyDirectory::name(&directory, company_id).await;

        assert_eq!(name.unwrap().as_deref(), Some("Cerealista"));
        assert_eq!(removed.unwrap(), None);
    }

    #[sqlx::test]
    async fn printable_forms_gets_the_kind_of_the_company_not_removed(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let removed = company_of(&pool, ana, "11.444.777/0001-61").await;
        sqlx::query("UPDATE party.companies SET deleted_at = now() WHERE id = $1")
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        let directory = PartyCompanyDirectory::new(pool);

        assert_eq!(
            printable_forms::CompanyDirectory::kind(&directory, company_id)
                .await
                .unwrap(),
            Some(shared_kernel::value_objects::CompanyKind::GrainMerchant)
        );
        assert_eq!(
            printable_forms::CompanyDirectory::kind(&directory, removed)
                .await
                .unwrap(),
            None
        );
    }
}
