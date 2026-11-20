pub(crate) mod integration_key_repository;
pub(crate) mod login_code_repository;
pub(crate) mod session_repository;

use std::sync::Arc;

use shared_kernel::RepositoryError;
use sqlx::PgPool;
use sqlx::migrate::Migrator;

use crate::application::usecases::clean_up::CleanUpUseCase;
use session_repository::PgSessionRepository;

pub(crate) static MIGRATOR: Migrator = sqlx::migrate!();

pub(crate) const INBOX: &str = "auth.inbox";

pub(crate) fn clean_up_usecase(pool: PgPool) -> CleanUpUseCase {
    CleanUpUseCase::new(Arc::new(PgSessionRepository::new(pool)))
}

pub(crate) fn db_error(error: sqlx::Error) -> RepositoryError {
    match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => {
            RepositoryError::Conflict(database.constraint().unwrap_or_default().to_string())
        }
        _ => RepositoryError::Unexpected(Box::new(error)),
    }
}

pub(crate) fn corrupt<E: std::error::Error + Send + Sync + 'static>(error: E) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

pub(crate) fn count(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod test_support {
    use sqlx::PgPool;

    pub(crate) async fn create_outbox(pool: &PgPool) {
        sqlx::raw_sql(
            "CREATE SCHEMA IF NOT EXISTS outbox; \
             CREATE TABLE IF NOT EXISTS outbox.events ( \
               id UUID PRIMARY KEY, \
               event_type TEXT NOT NULL, \
               payload JSONB NOT NULL, \
               sensitive BOOLEAN NOT NULL DEFAULT false, \
               created_at TIMESTAMPTZ NOT NULL DEFAULT now(), \
               attempts INT NOT NULL DEFAULT 0, \
               next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(), \
               last_error TEXT, \
               failed_at TIMESTAMPTZ)",
        )
        .execute(pool)
        .await
        .unwrap();
    }

    pub(crate) async fn outbox_types(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar("SELECT event_type FROM outbox.events ORDER BY event_type")
            .fetch_all(pool)
            .await
            .unwrap()
    }
}
