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
}

impl PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(!party::find_partners(&self.pool, company_id, &[partner_id])
            .await?
            .is_empty())
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(party::find_partners(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|partner| (partner.id, partner.name))
            .collect())
    }
}

#[async_trait]
impl inventory::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        PartyPartnerDirectory::exists(self, company_id, partner_id).await
    }

    async fn exists_including_removed(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        Ok(
            !party::find_partner_ids_including_removed(&self.pool, company_id, &[partner_id])
                .await?
                .is_empty(),
        )
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        PartyPartnerDirectory::names(self, company_id, ids).await
    }
}

#[async_trait]
impl weighing::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        PartyPartnerDirectory::exists(self, company_id, partner_id).await
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        PartyPartnerDirectory::names(self, company_id, ids).await
    }
}

#[async_trait]
impl finance::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        PartyPartnerDirectory::exists(self, company_id, partner_id).await
    }
}
