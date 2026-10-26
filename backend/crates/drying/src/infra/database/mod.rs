pub mod company_data_repository;
pub mod cost_item_repository;
pub mod dryer_repository;
pub mod export;
pub mod shift_repository;
pub mod silo_repository;

use shared_kernel::RepositoryError;

const INBOX: &str = "drying.inbox";

fn like_pattern(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

fn conflict(what: &str) -> RepositoryError {
    RepositoryError::Conflict(what.to_string())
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
