use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::value_objects::Document;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyPartnerDetails {
    pool: PgPool,
}

impl PartyPartnerDetails {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl fiscal::PartnerDirectory for PartyPartnerDetails {
    async fn details(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<fiscal::PartnerInfo>, UseCaseError> {
        Ok(party::find_partner_details(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|partner| fiscal::PartnerInfo {
                id: partner.id,
                name: partner.name,
                document: partner.document,
                state_registration: partner.state_registration,
                address: partner.address,
            })
            .collect())
    }

    async fn documents(
        &self,
        company_id: Uuid,
        partner_ids: &[Uuid],
    ) -> Result<Vec<fiscal::PartnerDocument>, UseCaseError> {
        Ok(
            party::find_fiscal_documents(&self.pool, company_id, partner_ids)
                .await?
                .into_iter()
                .map(|document| fiscal::PartnerDocument {
                    id: document.id,
                    partner_id: document.partner_id,
                    unit_name: document.unit_name,
                    document: document.document,
                    state_registration: document.state_registration,
                    address: document.address,
                    removed: document.removed,
                })
                .collect(),
        )
    }

    async fn by_documents(
        &self,
        company_id: Uuid,
        documents: &[Document],
    ) -> Result<Vec<fiscal::PartnerRef>, UseCaseError> {
        Ok(
            party::find_partners_by_document(&self.pool, company_id, documents)
                .await?
                .into_iter()
                .map(|partner| fiscal::PartnerRef {
                    id: partner.id,
                    name: partner.name,
                    document: partner.document,
                    removed: partner.removed,
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use fiscal::PartnerDirectory;

    use super::*;
    use crate::adapters::testing::{
        company_of, partner_of, partner_without_document_of, second_cnpj_of, sign_up,
    };

    #[sqlx::test]
    async fn gives_the_details_of_the_partners_of_the_company(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let directory = PartyPartnerDetails::new(pool);

        let partners = directory
            .details(company_id, &[joao, Uuid::now_v7()])
            .await
            .unwrap();

        assert_eq!(partners.len(), 1);
        assert_eq!(partners[0].id, joao);
        assert_eq!(partners[0].name, "João da Silva");
        assert_eq!(
            partners[0].document.as_ref().map(Document::as_str),
            Some("39053344705")
        );
        assert_eq!(partners[0].state_registration, None);
        assert_eq!(partners[0].address, None);
        assert!(
            directory
                .details(Uuid::now_v7(), &[joao])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn gives_every_document_of_the_partners_of_the_company(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let coop = partner_of(&pool, ana, company_id, "Cooperativa", "11222333000262").await;
        second_cnpj_of(&pool, company_id, coop, "11222333000343").await;
        let directory = PartyPartnerDetails::new(pool);

        let documents = directory.documents(company_id, &[coop]).await.unwrap();

        let seen: Vec<(Uuid, &str, bool)> = documents
            .iter()
            .map(|document| {
                (
                    document.partner_id,
                    document.document.as_str(),
                    document.removed,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (coop, "11222333000262", false),
                (coop, "11222333000343", false)
            ]
        );
        assert!(
            directory
                .documents(Uuid::now_v7(), &[coop])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn finds_the_partners_of_the_company_by_document(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let joao = partner_of(&pool, ana, company_id, "João da Silva", "39053344705").await;
        let directory = PartyPartnerDetails::new(pool);
        let known = Document::new("39053344705").unwrap();
        let unknown = Document::new("52998224725").unwrap();

        let found = directory
            .by_documents(company_id, &[known.clone(), unknown.clone()])
            .await
            .unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, joao);
        assert_eq!(found[0].name, "João da Silva");
        assert_eq!(found[0].document, known);
        assert!(!found[0].removed);
        assert!(
            directory
                .by_documents(Uuid::now_v7(), &[known])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test]
    async fn gives_a_partner_without_a_document_as_found_with_none(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, ana, "11.444.777/0001-61").await;
        let joao = partner_without_document_of(&pool, ana, company_id, "João", &["customer"]).await;
        let directory = PartyPartnerDetails::new(pool);

        let partners = directory.details(company_id, &[joao]).await.unwrap();

        assert_eq!(partners.len(), 1);
        assert_eq!(partners[0].id, joao);
        assert_eq!(partners[0].name, "João");
        assert_eq!(partners[0].document, None);
        assert!(
            directory
                .details(other_company, &[joao])
                .await
                .unwrap()
                .is_empty()
        );
    }
}
