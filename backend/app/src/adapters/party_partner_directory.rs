use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyPartnerDirectory {
    pool: PgPool,
}

impl PartyPartnerDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn exists_in(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(!party::find_partners(&self.pool, company_id, &[partner_id])
            .await?
            .is_empty())
    }

    async fn names_in(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let partners = party::find_partners(&self.pool, company_id, ids).await?;
        Ok(partners
            .into_iter()
            .map(|partner| (partner.id, partner.name))
            .collect())
    }
}

#[async_trait]
impl inventory::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        self.exists_in(company_id, partner_id).await
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.names_in(company_id, ids).await
    }
}

#[async_trait]
impl weighing::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        self.exists_in(company_id, partner_id).await
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.names_in(company_id, ids).await
    }
}

#[async_trait]
impl finance::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        self.exists_in(company_id, partner_id).await
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.names_in(company_id, ids).await
    }
}

#[cfg(test)]
mod tests {
    use inventory::PartnerDirectory;

    use super::*;
    use crate::adapters::testing::{company_of, partner_of, sign_up};

    #[sqlx::test]
    async fn finds_the_partners_of_the_company_and_their_names(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let directory = PartyPartnerDirectory::new(pool);

        assert!(directory.exists(company_id, joao).await.unwrap());
        assert!(!directory.exists(Uuid::now_v7(), joao).await.unwrap());
        assert!(!directory.exists(company_id, Uuid::now_v7()).await.unwrap());
        let names = directory
            .names(company_id, &[joao, Uuid::now_v7()])
            .await
            .unwrap();
        assert_eq!(names.len(), 1);
        assert_eq!(names[&joao], "João da Silva");
    }

    #[sqlx::test]
    async fn weighing_and_finance_get_the_same_partners(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let directory = PartyPartnerDirectory::new(pool);

        assert!(
            weighing::PartnerDirectory::exists(&directory, company_id, joao)
                .await
                .unwrap()
        );
        assert!(
            !finance::PartnerDirectory::exists(&directory, Uuid::now_v7(), joao)
                .await
                .unwrap()
        );
        let names = finance::PartnerDirectory::names(&directory, company_id, &[joao])
            .await
            .unwrap();
        assert_eq!(names[&joao], "João da Silva");
        assert!(
            weighing::PartnerDirectory::names(&directory, Uuid::now_v7(), &[joao])
                .await
                .unwrap()
                .is_empty()
        );
    }
}
