pub mod allocation_repository;
pub mod charge_profile_repository;
pub mod cost_center_repository;
pub mod defaults_repository;
pub mod document_repository;
pub mod export;
pub mod guide_repository;
pub mod import_repository;
pub(crate) mod open_month;
pub mod provision_opening_repository;
pub mod purge_repository;
pub mod revenue_code_repository;
pub mod rubric_repository;
pub mod run_repository;

#[cfg(test)]
mod guard_tests;
#[cfg(test)]
mod october_tests;
#[cfg(test)]
mod p4_tests;
#[cfg(test)]
pub(crate) mod qa_p2_tests;
#[cfg(test)]
pub(crate) mod qa_tests;
#[cfg(test)]
mod stored_values_tests;

use shared_kernel::{DomainError, RepositoryError};

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn conflict(constraint: &str) -> RepositoryError {
    RepositoryError::Conflict(constraint.to_string())
}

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

    pub fn action(entity_id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&Caller::system(None), "payroll.test", "test", entity_id)
    }

    pub async fn actions(pool: &PgPool, action: &str) -> Vec<serde_json::Value> {
        sqlx::query_scalar(
            "SELECT payload->'payload' FROM outbox.events
             WHERE event_type = 'ActionPerformed' AND payload->'payload'->>'action' = $1
             ORDER BY created_at, id",
        )
        .bind(action)
        .fetch_all(pool)
        .await
        .unwrap()
    }
}
