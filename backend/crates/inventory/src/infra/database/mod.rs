#[cfg(test)]
mod company_key_migration_tests;
pub mod company_stock_repository;
pub mod covered_tickets;
pub mod dashboard_queries;
pub mod export;
pub mod grain_debt_repository;
pub mod harvest_repository;
pub mod movement_repository;
pub mod old_exit_repository;
pub mod owner_exit_repository;
pub mod product_repository;
pub mod queries;
pub mod residue_setting_repository;
pub mod stock_balance_repository;
#[cfg(test)]
mod stored_values_tests;
pub mod undo_guard;
pub mod write_idempotency;

use shared_kernel::{DomainError, RepositoryError};

const INBOX: &str = "inventory.inbox";
const EXCLUSION_VIOLATION: &str = "23P01";
const DEADLOCK_DETECTED: &str = "40P01";

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn write_error(error: sqlx::Error) -> RepositoryError {
    match error.as_database_error() {
        Some(database) if database.code().as_deref() == Some(EXCLUSION_VIOLATION) => {
            RepositoryError::Conflict(database.constraint().unwrap_or("exclusion").to_string())
        }
        Some(database) if database.code().as_deref() == Some(DEADLOCK_DETECTED) => {
            RepositoryError::Conflict("deadlock".to_string())
        }
        _ => error.into(),
    }
}

#[cfg(test)]
mod company_negative_tests;
#[cfg(test)]
mod input_receipt_tests;
#[cfg(test)]
mod long_text_migration_tests;
#[cfg(test)]
mod old_exit_tests;
#[cfg(test)]
mod owner_exit_tests;
#[cfg(test)]
mod residue_report_tests;
#[cfg(test)]
pub(crate) mod testing {
    use shared_kernel::Caller;
    use shared_kernel::events::ActionPerformed;
    use sqlx::PgPool;
    use uuid::Uuid;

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

    pub fn action(entity_id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&Caller::system(None), "inventory.test", "test", entity_id)
    }
}
