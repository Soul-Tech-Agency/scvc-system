use std::time::Duration;

use async_trait::async_trait;
use auth::{CleanUpRequest, CleanUpUseCase};
use shared_kernel::{Caller, RepositoryError, UseCaseError, outbox};
use sqlx::PgPool;

use super::{DAILY, Job};

pub struct AuthCleanupJob {
    pool: PgPool,
    usecase: CleanUpUseCase,
}

impl AuthCleanupJob {
    pub fn new(pool: PgPool, usecase: CleanUpUseCase) -> Self {
        Self { pool, usecase }
    }

    async fn expire_sensitive_events(&self) -> Result<u64, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let expired = outbox::expire_sensitive(&mut tx).await?;
        tx.commit().await?;
        Ok(expired)
    }
}

#[async_trait]
impl Job for AuthCleanupJob {
    fn name(&self) -> &'static str {
        "auth_cleanup"
    }

    fn lock_key(&self) -> i64 {
        0x5343_5643_0003
    }

    fn period(&self) -> Duration {
        DAILY
    }

    async fn run(&self) -> Result<String, UseCaseError> {
        let response = self
            .usecase
            .handle(&Caller::system(None), CleanUpRequest)
            .await?;
        let expired = self.expire_sensitive_events().await?;
        Ok(format!(
            "deleted {} codes and {} sessions, cleared {} expired sensitive events",
            response.codes, response.sessions, expired
        ))
    }
}

#[cfg(test)]
mod qa_tests {
    use chrono::Utc;
    use shared_kernel::events::{EventEnvelope, LoginCodeRequested, UserConfirmed};
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};
    use uuid::Uuid;

    use super::*;

    fn login_code(expires_in: chrono::Duration) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(None),
            &LoginCodeRequested {
                user_id: Uuid::now_v7(),
                purpose: LoginCodePurpose::Login,
                channel: Channel::Email,
                destination: "ana@example.com".into(),
                code: "123456".into(),
                expires_at: Utc::now() + expires_in,
            },
        )
    }

    async fn state(pool: &PgPool, id: Uuid) -> (bool, serde_json::Value) {
        sqlx::query_as("SELECT failed_at IS NOT NULL, payload FROM outbox.events WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn the_job_clears_only_expired_sensitive_events(pool: PgPool) {
        auth::migrate(&pool).await.unwrap();
        let expired = login_code(chrono::Duration::minutes(-1));
        let valid = login_code(chrono::Duration::minutes(10));
        let plain = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: Uuid::now_v7(),
            },
        );
        let mut conn = pool.acquire().await.unwrap();
        outbox::enqueue_events(&mut conn, &[expired.clone(), valid.clone(), plain.clone()])
            .await
            .unwrap();
        drop(conn);
        let job = AuthCleanupJob::new(pool.clone(), auth::clean_up_usecase(pool.clone()));

        let outcome = job.run().await.unwrap();

        assert!(outcome.ends_with("cleared 1 expired sensitive events"));
        assert_eq!(
            state(&pool, expired.id).await,
            (true, serde_json::json!({}))
        );
        let (failed, payload) = state(&pool, valid.id).await;
        assert!(!failed);
        assert_eq!(payload["payload"]["code"], "123456");
        assert!(!state(&pool, plain.id).await.0);
        let last_error: Option<String> =
            sqlx::query_scalar("SELECT last_error FROM outbox.events WHERE id = $1")
                .bind(expired.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(last_error.as_deref(), Some("sensitive event expired"));
    }
}
