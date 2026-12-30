pub mod application_repository;
pub mod company_data_repository;
pub mod dashboard_queries;
pub mod export;
pub mod field_repository;
pub mod harvest_record_repository;
pub mod machine_repository;
pub mod payroll_queries;
pub mod planting_repository;
pub mod property_repository;
#[cfg(test)]
mod qa_payroll_queries_tests;
pub mod queries;
#[cfg(test)]
mod tests;
pub mod write_idempotency;

use shared_kernel::{DomainError, RepositoryError};

const INBOX: &str = "farming.inbox";

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn conflict(what: &str) -> RepositoryError {
    RepositoryError::Conflict(what.to_string())
}

fn expect_one(affected: u64, table: &str) -> Result<(), RepositoryError> {
    if affected == 1 {
        Ok(())
    } else {
        Err(conflict(table))
    }
}

fn like_pattern(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

#[cfg(test)]
pub(crate) mod testing {
    use shared_kernel::events::{ActionPerformed, EventEnvelope};
    use sqlx::PgPool;

    pub async fn migrate(pool: &PgPool) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(pool).await.unwrap();
        crate::migrate(pool).await.unwrap();
    }

    pub async fn actions(pool: &PgPool) -> Vec<ActionPerformed> {
        let rows: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed'
             ORDER BY created_at, id",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|row| {
                serde_json::from_value::<EventEnvelope>(row)
                    .unwrap()
                    .decode()
                    .unwrap()
            })
            .collect()
    }
}
