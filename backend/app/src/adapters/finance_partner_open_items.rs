use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct FinancePartnerOpenItems {
    pool: PgPool,
}

impl FinancePartnerOpenItems {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl party::FinanceDirectory for FinancePartnerOpenItems {
    async fn partner_open_items(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<party::PartnerOpenItems, UseCaseError> {
        let open = finance::find_partner_open_items(&self.pool, company_id, partner_id).await?;
        Ok(party::PartnerOpenItems {
            title: open.title,
            contract: open.contract,
        })
    }
}
