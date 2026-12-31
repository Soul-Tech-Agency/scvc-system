pub mod assistant_confirmation_repository;
pub mod assistant_repository;
pub mod credential_repository;
pub mod integration_key_repository;
#[allow(dead_code)]
pub mod login_activity_repository;
pub mod login_code_repository;
pub mod queries;
pub mod session_repository;

use shared_kernel::{DomainError, RepositoryError};

use crate::application::repositories::traits::assistant_repository::RETRY_CONFLICT;

const INBOX: &str = "auth.inbox";
const DEADLOCK_DETECTED: &str = "40P01";
const SERIALIZATION_FAILURE: &str = "40001";

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn retryable(error: RepositoryError) -> RepositoryError {
    let RepositoryError::Unexpected(source) = &error else {
        return error;
    };
    let code = source
        .downcast_ref::<sqlx::Error>()
        .and_then(sqlx::Error::as_database_error)
        .and_then(|database| database.code());
    match code.as_deref() {
        Some(DEADLOCK_DETECTED | SERIALIZATION_FAILURE) => {
            RepositoryError::Conflict(RETRY_CONFLICT.to_string())
        }
        _ => error,
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use sqlx::PgPool;

    pub async fn migrate(pool: &PgPool) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(pool).await.unwrap();
        crate::migrate(pool).await.unwrap();
    }

    pub async fn outbox_types(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY event_type")
            .fetch_all(pool)
            .await
            .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;

    async fn raised(pool: &PgPool, code: &str) -> RepositoryError {
        let sql = format!("DO $$ BEGIN RAISE EXCEPTION 'aborted' USING ERRCODE = '{code}'; END $$");
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(pool)
            .await
            .map(|_| ())
            .map_err(RepositoryError::from)
            .unwrap_err()
    }

    #[sqlx::test(migrations = false)]
    async fn a_deadlock_or_serialization_failure_is_a_retryable_conflict(pool: PgPool) {
        for code in [DEADLOCK_DETECTED, SERIALIZATION_FAILURE] {
            assert!(matches!(
                retryable(raised(&pool, code).await),
                RepositoryError::Conflict(reason) if reason == RETRY_CONFLICT
            ));
        }
        assert!(matches!(
            retryable(raised(&pool, "P0001").await),
            RepositoryError::Unexpected(_)
        ));
        assert!(matches!(
            retryable(RepositoryError::Conflict("auth.assistant_codes".to_string())),
            RepositoryError::Conflict(reason) if reason == "auth.assistant_codes"
        ));
    }
}
