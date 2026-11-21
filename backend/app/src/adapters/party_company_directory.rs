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
}

#[async_trait]
impl inventory::CompanyDirectory for PartyCompanyDirectory {
    async fn documents(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, Document>, UseCaseError> {
        Ok(party::find_companies(&self.pool, ids)
            .await?
            .into_iter()
            .map(|company| (company.id, company.document))
            .collect())
    }
}
