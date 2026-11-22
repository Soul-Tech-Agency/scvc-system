use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct AuditActorDirectory {
    pool: PgPool,
}

impl AuditActorDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl audit::ActorDirectory for AuditActorDirectory {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
        key_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let mut names = HashMap::new();
        if !user_ids.is_empty() {
            names.extend(party::find_member_names(&self.pool, company_id, user_ids).await?);
        }
        if !key_ids.is_empty() {
            names.extend(auth::find_key_names(&self.pool, company_id, key_ids).await?);
        }
        Ok(names)
    }
}
