use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

/// The rights that keep an import batch alive: `invoice:create` or `invoice_import:create`
/// (ADR 0018 G-2, G-4, Note 3).
const IMPORT_RIGHTS: [&str; 2] = [fiscal::INVOICE_CREATE_PERMISSION, fiscal::IMPORT_PERMISSION];

pub struct AuthIntegrationKeyDirectory {
    pool: PgPool,
}

impl AuthIntegrationKeyDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl fiscal::IntegrationKeyDirectory for AuthIntegrationKeyDirectory {
    async fn is_active(&self, company_id: Uuid, key_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(auth::is_integration_key_active(&self.pool, company_id, key_id, &IMPORT_RIGHTS).await?)
    }
}

#[cfg(test)]
mod tests {
    use fiscal::IntegrationKeyDirectory;

    use super::*;
    use crate::adapters::testing::{company_of, sign_up};

    async fn key(pool: &PgPool, company_id: Uuid, permissions: &[&str]) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO auth.integration_keys
               (id, company_id, name, secret_hash, last_four, permissions, created_by, created_at)
             VALUES ($1, $2, $3, 'hash', 'abcd', $4, $5, now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(format!("key {id}"))
        .bind(permissions)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test]
    async fn only_a_live_key_of_the_company_with_an_import_right_is_active(pool: PgPool) {
        auth::migrate(&pool).await.unwrap();
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "ana@example.com", "+5514999999999", "52998224725").await;
        let company = company_of(&pool, ana, "11.222.333/0001-81").await;
        let other = company_of(&pool, ana, "11.444.777/0001-61").await;
        let directory = AuthIntegrationKeyDirectory::new(pool.clone());
        let live = key(&pool, company, &["invoice_import:create", "invoice:create"]).await;
        let broad = key(&pool, company, &["invoice:create"]).await;
        let without_right = key(&pool, company, &["invoice:read"]).await;
        let revoked = key(&pool, company, &["invoice_import:create"]).await;
        sqlx::query("UPDATE auth.integration_keys SET revoked_at = now() WHERE id = $1")
            .bind(revoked)
            .execute(&pool)
            .await
            .unwrap();

        assert!(directory.is_active(company, live).await.unwrap());
        assert!(directory.is_active(company, broad).await.unwrap());
        assert!(!directory.is_active(company, without_right).await.unwrap());
        assert!(!directory.is_active(company, revoked).await.unwrap());
        assert!(!directory.is_active(other, live).await.unwrap());
        assert!(!directory.is_active(company, Uuid::now_v7()).await.unwrap());
    }
}
