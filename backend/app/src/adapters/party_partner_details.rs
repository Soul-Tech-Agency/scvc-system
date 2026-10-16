use async_trait::async_trait;
use shared_kernel::UseCaseError;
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
}

#[cfg(test)]
mod tests {
    use fiscal::PartnerDirectory;

    use super::*;
    use crate::adapters::testing::{company_of, partner_of, sign_up};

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
        assert_eq!(partners[0].document.as_str(), "39053344705");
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
}
