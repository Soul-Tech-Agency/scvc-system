use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyAuthActorDirectory {
    pool: PgPool,
}

impl PartyAuthActorDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl audit::ActorDirectory for PartyAuthActorDirectory {
    async fn user_names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(party::find_user_contacts(&self.pool, ids)
            .await?
            .into_iter()
            .map(|user| (user.user_id, user.name))
            .collect())
    }

    async fn integration_key_names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        Ok(auth::find_integration_keys(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|key| (key.id, key.name))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use audit::ActorDirectory;
    use serde_json::json;
    use tower::ServiceExt;

    use super::*;

    async fn sign_up(pool: &PgPool, name: &str) -> Uuid {
        let guard = crate::adapters::partner_purge_guard(pool);
        let response = party::router(
            pool.clone(),
            party::PERMISSIONS.into(),
            guard,
            std::sync::Arc::new(crate::adapters::AuditPaymentAccountChanges::new(
                pool.clone(),
            )),
            std::sync::Arc::new(crate::adapters::PartyEmployeeHistory::new(pool.clone())),
            std::sync::Arc::new(crate::adapters::FiscalNoteDirectory::new(pool.clone())),
        )
        .oneshot(
            axum::http::Request::post("/users")
                .header("content-type", "application/json")
                .extension(shared_kernel::Caller::new(
                    None,
                    shared_kernel::CallerKind::Anonymous,
                ))
                .body(axum::body::Body::from(
                    json!({
                        "name": name,
                        "email": "ana@example.com",
                        "phone": "+5514999999999",
                        "document": "52998224725",
                        "confirmation_channel": "email"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::CREATED);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        body["data"]["id"].as_str().unwrap().parse().unwrap()
    }

    async fn key(pool: &PgPool, company_id: Uuid, name: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO auth.integration_keys
               (id, company_id, name, secret_hash, last_four, permissions, created_by, created_at)
             VALUES ($1, $2, $3, 'hash', 'abcd', ARRAY['ticket:read'], $4, now())",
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

    #[sqlx::test]
    async fn names_the_users_by_their_profile(pool: PgPool) {
        party::migrate(&pool).await.unwrap();
        let ana = sign_up(&pool, "Ana Souza").await;
        let unknown = Uuid::now_v7();

        let names = PartyAuthActorDirectory::new(pool)
            .user_names(&[ana, unknown])
            .await
            .unwrap();

        assert_eq!(names, HashMap::from([(ana, "Ana Souza".to_string())]));
    }

    #[sqlx::test]
    async fn names_only_the_keys_of_the_company(pool: PgPool) {
        auth::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let scale = key(&pool, company_id, "Automação da balança").await;
        let elsewhere = key(&pool, Uuid::now_v7(), "Outra").await;

        let names = PartyAuthActorDirectory::new(pool)
            .integration_key_names(company_id, &[scale, elsewhere])
            .await
            .unwrap();

        assert_eq!(
            names,
            HashMap::from([(scale, "Automação da balança".to_string())])
        );
    }
}
