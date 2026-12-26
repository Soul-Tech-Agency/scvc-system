pub mod company_data_repository;
pub mod export;
pub mod purchase_request_repository;
pub mod queries;
pub mod quote_file_repository;
pub mod settings_repository;
pub mod write_idempotency;

use std::sync::Arc;

use shared_kernel::{DomainError, RepositoryError};
use sqlx::PgPool;

use crate::application::usecases::Repositories;

const INBOX: &str = "procurement.inbox";

pub fn repositories(pool: &PgPool) -> Repositories {
    Repositories {
        requests: Arc::new(
            purchase_request_repository::PgPurchaseRequestRepository::new(pool.clone()),
        ),
        settings: Arc::new(settings_repository::PgSettingsRepository::new(pool.clone())),
    }
}

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

#[cfg(test)]
mod tests;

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
