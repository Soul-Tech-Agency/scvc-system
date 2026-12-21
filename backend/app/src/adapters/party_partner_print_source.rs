use async_trait::async_trait;
use printable_forms::PartnerPrint;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyPartnerPrintSource {
    pool: PgPool,
}

impl PartyPartnerPrintSource {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

pub(crate) fn partner_print(partner: party::PartnerPrint) -> PartnerPrint {
    PartnerPrint {
        id: partner.id,
        name: partner.name,
        document: partner.document,
        state_registration: partner.state_registration,
        address: partner.address,
        phone: partner.phone,
        removed: partner.removed,
    }
}

#[async_trait]
impl printable_forms::PartnerPrintSource for PartyPartnerPrintSource {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<PartnerPrint>, UseCaseError> {
        Ok(
            party::find_partners_for_print(&self.pool, company_id, &[id])
                .await?
                .into_iter()
                .find(|partner| partner.id == id)
                .map(partner_print),
        )
    }
}

#[cfg(test)]
mod tests {
    use printable_forms::PartnerPrintSource;

    use super::*;
    use crate::adapters::testing::{company_of, partner_of, sign_up};

    #[sqlx::test]
    async fn gives_the_partner_of_the_company_removed_ones_included(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let partner_id = partner_of(&pool, ana, company_id, "Maria Lima", "390.533.447-05").await;
        sqlx::query("UPDATE party.partners SET deleted_at = now() WHERE id = $1")
            .bind(partner_id)
            .execute(&pool)
            .await
            .unwrap();
        let source = PartyPartnerPrintSource::new(pool);

        let partner = source.find(company_id, partner_id).await.unwrap().unwrap();

        assert_eq!(partner.name, "Maria Lima");
        assert_eq!(
            partner
                .document
                .map(|document| document.as_str().to_string()),
            Some("39053344705".to_string())
        );
        assert!(partner.phone.is_some());
        assert!(partner.removed);
    }

    #[sqlx::test]
    async fn another_companys_partner_is_none(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other_company = company_of(&pool, ana, "11.444.777/0001-61").await;
        let partner_id =
            partner_of(&pool, ana, other_company, "Maria Lima", "390.533.447-05").await;
        let source = PartyPartnerPrintSource::new(pool);

        assert_eq!(source.find(company_id, partner_id).await.unwrap(), None);
        assert!(
            source
                .find(other_company, partner_id)
                .await
                .unwrap()
                .is_some()
        );
    }
}
