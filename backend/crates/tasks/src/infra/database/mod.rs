pub mod area_repository;
pub mod attachment_repository;
pub mod company_data_repository;
pub mod export;
#[cfg(test)]
mod long_text_migration_tests;
pub mod observation_repository;
pub mod queries;
pub mod routine_repository;
pub mod routine_run_repository;
pub mod sector_repository;
pub mod task_comment_repository;
pub mod task_file_repository;
pub mod task_repository;
pub mod task_step_repository;
pub mod task_timeline_repository;
#[cfg(test)]
mod tests;
pub mod unit_of_work;
pub mod write_idempotency;

use shared_kernel::{DomainError, RepositoryError};
use uuid::Uuid;

use crate::enterprise::value_objects::person_ref::PersonRef;

const INBOX: &str = "tasks.inbox";

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn conflict(what: &str) -> RepositoryError {
    RepositoryError::Conflict(what.to_string())
}

/// The people of two columns read in the same order.
fn people(
    user_ids: Vec<Option<Uuid>>,
    partner_ids: Vec<Option<Uuid>>,
) -> Result<Vec<PersonRef>, RepositoryError> {
    user_ids
        .into_iter()
        .zip(partner_ids)
        .map(|(user_id, partner_id)| PersonRef::restore(user_id, partner_id).map_err(corrupt))
        .collect()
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
