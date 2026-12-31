use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyCompanyLinkDirectory {
    pool: PgPool,
}

impl PartyCompanyLinkDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl inventory::CompanyLinkDirectory for PartyCompanyLinkDirectory {
    async fn links_of_farm(
        &self,
        farm_company_id: Uuid,
    ) -> Result<Vec<inventory::CompanyLinkSummary>, UseCaseError> {
        Ok(
            party::find_company_links_of_farm(&self.pool, farm_company_id)
                .await?
                .into_iter()
                .map(|link| inventory::CompanyLinkSummary {
                    link_id: link.link_id,
                    grain_merchant_company_id: link.grain_merchant_company_id,
                    grain_merchant_name: link.grain_merchant_name,
                    partner_id: link.partner_id,
                    partner_removed: link.partner_removed,
                })
                .collect(),
        )
    }

    async fn partner_is_the_farm(
        &self,
        farm_company_id: Uuid,
        link: &inventory::CompanyLinkSummary,
    ) -> Result<bool, UseCaseError> {
        let Some(farm) = party::find_company_document(&self.pool, farm_company_id).await? else {
            return Ok(false);
        };
        Ok(
            party::find_partners_by_document(&self.pool, link.grain_merchant_company_id, &[farm])
                .await?
                .into_iter()
                .any(|partner| partner.id == link.partner_id && !partner.removed),
        )
    }
}

#[cfg(test)]
mod tests {
    use inventory::CompanyLinkDirectory;

    use super::*;
    use crate::adapters::testing::{company_of, partner_of, second_cnpj_of, sign_up};

    #[sqlx::test]
    async fn gives_the_farms_links_and_compares_the_documents_as_they_are_now(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let merchant = company_of(&pool, ana, "11.222.333/0001-81").await;
        let farm = company_of(&pool, ana, "11.444.777/0001-61").await;
        let partner_id = partner_of(&pool, ana, merchant, "Fazenda", "11.444.777/0001-61").await;
        let link_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.company_links
               (id, farm_company_id, grain_merchant_company_id, partner_id, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, now())",
        )
        .bind(link_id)
        .bind(farm)
        .bind(merchant)
        .bind(partner_id)
        .bind(ana)
        .execute(&pool)
        .await
        .unwrap();
        let directory = PartyCompanyLinkDirectory::new(pool.clone());

        let links = directory.links_of_farm(farm).await.unwrap();

        assert_eq!(
            links,
            [inventory::CompanyLinkSummary {
                link_id,
                grain_merchant_company_id: merchant,
                grain_merchant_name: "Cerealista".to_string(),
                partner_id,
                partner_removed: false,
            }]
        );
        assert!(directory.links_of_farm(merchant).await.unwrap().is_empty());
        assert!(
            directory
                .partner_is_the_farm(farm, &links[0])
                .await
                .unwrap()
        );
        assert!(
            !directory
                .partner_is_the_farm(Uuid::now_v7(), &links[0])
                .await
                .unwrap()
        );
        sqlx::query("UPDATE party.partners SET document = '11144477735' WHERE id = $1")
            .bind(partner_id)
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            !directory
                .partner_is_the_farm(farm, &links[0])
                .await
                .unwrap()
        );
        second_cnpj_of(&pool, merchant, partner_id, "11444777000242").await;
        assert!(
            directory
                .partner_is_the_farm(farm, &links[0])
                .await
                .unwrap(),
            "one of the partner's CNPJs is the farm's"
        );
        sqlx::query(
            "UPDATE party.partner_documents SET removed_at = now()
             WHERE partner_id = $1 AND document = '11444777000161'",
        )
        .bind(partner_id)
        .execute(&pool)
        .await
        .unwrap();
        assert!(
            !directory
                .partner_is_the_farm(farm, &links[0])
                .await
                .unwrap()
        );
    }
}
