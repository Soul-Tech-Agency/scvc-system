use std::sync::Arc;

use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::usecases::assistant::clean_up::{
    CleanUpAssistantRequest, CleanUpAssistantUseCase,
};
use crate::application::usecases::assistant::remove_company::{
    RemoveLostCompanyRequest, RemoveLostCompanyUseCase,
};
use crate::application::usecases::clean_up::{CleanUpRequest, CleanUpUseCase};
use crate::enterprise::entities::assistant_connection::{CompanyRemoval, CompanyRemovalReason};
use crate::infra::database::assistant_repository::PgAssistantRepository;
use crate::infra::database::credential_repository::PgCredentialRepository;

pub async fn clean_up(pool: PgPool, request_id: Option<Uuid>) -> Result<usize, UseCaseError> {
    let usecase = CleanUpUseCase::new(Arc::new(PgCredentialRepository::new(pool.clone())));
    let response = usecase
        .handle(&Caller::system(request_id), CleanUpRequest)
        .await?;
    let assistant = CleanUpAssistantUseCase::new(Arc::new(PgAssistantRepository::new(pool)))
        .handle(&Caller::system(request_id), CleanUpAssistantRequest)
        .await?;
    let deleted = response.data.sessions
        + response.data.login_codes
        + response.data.login_code_attempts
        + assistant.data;
    Ok(usize::try_from(deleted).unwrap_or(usize::MAX))
}

pub async fn remove_assistant_connection_company(
    pool: PgPool,
    request_id: Option<Uuid>,
    connection_id: Uuid,
    row_id: Uuid,
    reason: CompanyRemovalReason,
) -> Result<CompanyRemoval, UseCaseError> {
    let response = RemoveLostCompanyUseCase::new(Arc::new(PgAssistantRepository::new(pool)))
        .handle(
            &Caller::system(request_id),
            RemoveLostCompanyRequest {
                connection_id,
                row_id,
                reason,
            },
        )
        .await?;
    Ok(response.data)
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};

    use super::*;
    use crate::infra::database::testing::migrate;

    #[sqlx::test(migrations = false)]
    async fn deletes_the_old_codes_tries_and_sessions_and_records_one_action(pool: PgPool) {
        migrate(&pool).await;
        let old = Utc::now() - TimeDelta::days(40);
        sqlx::query(
            "INSERT INTO auth.login_codes
               (id, user_id, purpose, channel, destination, code_hash, expires_at, created_at)
             VALUES ($1, $2, 'login', 'email', 'ana@example.com', 'h', $3, $3)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(old)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO auth.sessions (id, user_id, token_hash, created_at, expires_at, ended_at)
             VALUES ($1, $2, 'h', $3, $3, $3)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(old)
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO auth.login_code_attempts (id, user_id, login_code_id, attempted_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .bind(old)
        .execute(&pool)
        .await
        .unwrap();

        let deleted = clean_up(pool.clone(), None).await.unwrap();
        let again = clean_up(pool.clone(), None).await.unwrap();

        assert_eq!(deleted, 3);
        assert_eq!(again, 0);
        let actions: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0]["payload"]["action"], "auth.clean_up");
        assert_eq!(actions[0]["actor"], serde_json::json!({ "kind": "system" }));
    }
}
