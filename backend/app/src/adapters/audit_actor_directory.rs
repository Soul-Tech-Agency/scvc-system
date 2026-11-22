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

#[cfg(test)]
mod tests {
    use audit::ActorDirectory;

    use super::*;

    async fn member(pool: &PgPool, company_id: Uuid, name: &str) -> Uuid {
        let user_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.users (id, name, email, phone, document, confirmed_at, created_at) \
             VALUES ($1, $2, $3, $4, '52998224725', now(), now())",
        )
        .bind(user_id)
        .bind(name)
        .bind(format!("{user_id}@example.com"))
        .bind(user_id.simple().to_string())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO party.members (id, company_id, user_id, role, created_at) \
             VALUES ($1, $2, $3, 'restricted', now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(user_id)
        .execute(pool)
        .await
        .unwrap();
        user_id
    }

    async fn key(pool: &PgPool, company_id: Uuid, name: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO auth.integration_keys \
             (id, company_id, name, secret_hash, last_four, permissions, created_by, created_at) \
             VALUES ($1, $2, $3, 'hash', 'abcd', ARRAY['ticket:create'], $4, now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(name)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn merges_the_members_and_the_keys_names_of_the_company(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        auth::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.companies (id, name, document, kind, created_at) \
             VALUES ($1, 'Fazenda', '11222333000181', 'farm', now())",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        let user_id = member(&pool, company_id, "Ana Souza").await;
        let key_id = key(&pool, company_id, "ERP").await;
        let other_key = key(&pool, Uuid::now_v7(), "Outra").await;

        let names = AuditActorDirectory::new(pool)
            .names(company_id, &[user_id, key_id], &[key_id, other_key])
            .await
            .unwrap();

        assert_eq!(
            names,
            HashMap::from([
                (user_id, "Ana Souza".to_string()),
                (key_id, "ERP".to_string()),
            ])
        );
    }
}
