use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use inventory::CompanyLinkDirectory;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use super::{PartyCompanyLinkDirectory, PartyMembershipDirectory};

const GRAMS_PER_KG: i64 = 1_000;

pub struct FarmingGrainMerchantTickets {
    pool: PgPool,
}

impl FarmingGrainMerchantTickets {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn tickets(
        &self,
        company_id: Uuid,
        found: Vec<weighing::ServiceTicketSummary>,
    ) -> Result<Vec<farming::MerchantTicket>, UseCaseError> {
        let mut product_ids: Vec<Uuid> = found.iter().filter_map(|row| row.product_id).collect();
        product_ids.sort();
        product_ids.dedup();
        let names: HashMap<Uuid, String> = if product_ids.is_empty() {
            HashMap::new()
        } else {
            inventory::find_products(&self.pool, company_id, &product_ids)
                .await?
                .into_iter()
                .map(|product| (product.id, product.name))
                .collect()
        };
        Ok(found
            .into_iter()
            .filter_map(|row| {
                Some(farming::MerchantTicket {
                    id: row.id,
                    code: row.scale_code,
                    product_name: row.product_id.and_then(|id| names.get(&id).cloned()),
                    weighed_at: row.second_weighing_at,
                    net_grams: i64::from(row.net_weight_kg) * GRAMS_PER_KG,
                    final_grams: row.final_weight_grams?,
                })
            })
            .collect())
    }
}

#[async_trait]
impl farming::GrainMerchantTickets for FarmingGrainMerchantTickets {
    async fn linked_to(&self, farm_id: Uuid) -> Result<Vec<farming::LinkedMerchant>, UseCaseError> {
        let links = PartyCompanyLinkDirectory::new(self.pool.clone());
        let mut merchants = Vec::new();
        for link in links.links_of_farm(farm_id).await? {
            let document_mismatch =
                !link.partner_removed && !links.partner_is_the_farm(farm_id, &link).await?;
            merchants.push(farming::LinkedMerchant {
                company_id: link.grain_merchant_company_id,
                name: link.grain_merchant_name,
                partner_id: link.partner_id,
                partner_removed: link.partner_removed,
                document_mismatch,
            });
        }
        Ok(merchants)
    }

    async fn allows(&self, merchant_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError> {
        let memberships = PartyMembershipDirectory::new(self.pool.clone());
        weighing::MembershipDirectory::allows(&memberships, merchant_id, user_id, "ticket:read")
            .await
    }

    async fn search(
        &self,
        merchant: &farming::LinkedMerchant,
        from: NaiveDate,
        to: NaiveDate,
        limit: u8,
    ) -> Result<Vec<farming::MerchantTicket>, UseCaseError> {
        let found = weighing::find_owner_tickets(
            &self.pool,
            merchant.company_id,
            merchant.partner_id,
            from,
            to,
            limit,
        )
        .await?;
        self.tickets(merchant.company_id, found).await
    }

    async fn find(
        &self,
        merchant: &farming::LinkedMerchant,
        ids: &[Uuid],
    ) -> Result<Vec<farming::MerchantTicket>, UseCaseError> {
        let found = weighing::find_service_tickets(&self.pool, merchant.company_id, ids)
            .await?
            .into_iter()
            .filter(|ticket| {
                ticket.owner_id == Some(merchant.partner_id)
                    && ticket.direction == "inbound"
                    && !ticket.third_party
                    && ticket.stock_status == "posted"
            })
            .collect();
        self.tickets(merchant.company_id, found).await
    }
}

#[cfg(test)]
mod tests {
    use farming::GrainMerchantTickets;

    use super::*;
    use crate::adapters::testing::{add_member, company_of, partner_of, product_of, sign_up};

    async fn ticket_of(pool: &PgPool, company: Uuid, partner: Uuid, product: Uuid) -> Uuid {
        let (id, scale) = (Uuid::now_v7(), Uuid::now_v7());
        let (producer_alias, product_alias) = (Uuid::now_v7(), Uuid::now_v7());
        let sql = format!(
            "INSERT INTO weighing.scales (id, company_id, name, responsible_user_id, created_at)
             VALUES ('{scale}', '{company}', '{scale}', '{id}', now());
             INSERT INTO weighing.participant_aliases
               (id, company_id, scale_id, partner_type, external_id, normalized_name, partner_id,
                own_stock, created_at)
             VALUES ('{producer_alias}', '{company}', '{scale}', 'producer', 'p', '', '{partner}',
                     false, now());
             INSERT INTO weighing.product_aliases
               (id, company_id, scale_id, external_id, normalized_name, product_id, created_at)
             VALUES ('{product_alias}', '{company}', '{scale}', 's', '', '{product}', now());
             INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
                third_party, sent_fingerprint, created_at)
             VALUES ('{id}', '{company}', '{scale}', 't', '4521', 'inbound', 15000, 45000, 600500,
                     '2026-03-10T22:30:00-03:00', '2026-03-10T23:30:00-03:00', false, 'f', now());
             INSERT INTO weighing.ticket_participants (ticket_id, partner_type, alias_id)
             VALUES ('{id}', 'producer', '{producer_alias}');
             INSERT INTO weighing.ticket_products (ticket_id, alias_id)
             VALUES ('{id}', '{product_alias}');
             INSERT INTO weighing.ticket_stock (ticket_id, stock_status, stock_movement_id)
             VALUES ('{id}', 'posted', '{scale}');"
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(pool)
            .await
            .unwrap();
        id
    }

    #[sqlx::test]
    async fn reads_only_the_farm_s_own_tickets_in_the_linked_grain_merchant(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        inventory::migrate(&pool).await.unwrap();
        weighing::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let bruno = sign_up(&pool, "bruno@example.com", "+5514988888888", "39053344705").await;
        let carla = sign_up(&pool, "carla@example.com", "+5514977777777", "11144477735").await;
        let merchant_id = company_of(&pool, ana, "11.222.333/0001-81").await;
        let farm_id = company_of(&pool, carla, "11.444.777/0001-61").await;
        let farmer = partner_of(&pool, ana, merchant_id, "Carla", "11.444.777/0001-61").await;
        let stranger = partner_of(&pool, ana, merchant_id, "Bruno", "39053344705").await;
        add_member(
            &pool,
            ana,
            merchant_id,
            "bruno@example.com",
            &["ticket:read"],
        )
        .await;
        sqlx::query(
            "INSERT INTO party.company_links
               (id, farm_company_id, grain_merchant_company_id, partner_id, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, now())",
        )
        .bind(Uuid::now_v7())
        .bind(farm_id)
        .bind(merchant_id)
        .bind(farmer)
        .bind(ana)
        .execute(&pool)
        .await
        .unwrap();
        let soy = product_of(
            &pool,
            merchant_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        let own = ticket_of(&pool, merchant_id, farmer, soy).await;
        let foreign = ticket_of(&pool, merchant_id, stranger, soy).await;
        let directory = FarmingGrainMerchantTickets::new(pool.clone());
        let day = "2026-03-10".parse().unwrap();

        let merchants = directory.linked_to(farm_id).await.unwrap();
        assert_eq!(merchants.len(), 1);
        let merchant = &merchants[0];
        assert_eq!(
            (merchant.company_id, merchant.partner_id),
            (merchant_id, farmer)
        );
        assert!(!merchant.document_mismatch);
        assert!(directory.linked_to(merchant_id).await.unwrap().is_empty());

        let listed = directory.search(merchant, day, day, 10).await.unwrap();
        let found = directory.find(merchant, &[own, foreign]).await.unwrap();
        assert_eq!(listed, found);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].id, found[0].code.as_str()), (own, "4521"));
        assert_eq!(found[0].product_name.as_deref(), Some("Soja"));
        assert_eq!(found[0].weighed_on(), day);
        assert_eq!(found[0].net_grams, 30_000_000);
        assert_eq!(found[0].final_grams, 29_399_500);

        assert!(directory.allows(merchant_id, bruno).await.unwrap());
        assert!(!directory.allows(merchant_id, carla).await.unwrap());

        let change = async |statement: &'static str| {
            sqlx::query(statement)
                .bind(farmer)
                .execute(&pool)
                .await
                .unwrap();
            directory.linked_to(farm_id).await.unwrap()
        };
        let another_document =
            change("UPDATE party.partners SET document = '11144477735' WHERE id = $1").await;
        assert!(another_document[0].document_mismatch);
        let removed = change("UPDATE party.partners SET deleted_at = now() WHERE id = $1").await;
        assert!(removed[0].partner_removed && !removed[0].document_mismatch);
    }
}
