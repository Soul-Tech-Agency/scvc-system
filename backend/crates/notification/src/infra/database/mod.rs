pub mod delivery_repository;

#[cfg(test)]
mod changed_template_migration_tests;
#[cfg(test)]
mod login_tries_template_migration_tests;
#[cfg(test)]
mod reopen_template_migration_tests;
#[cfg(test)]
mod scale_templates_migration_tests;

use shared_kernel::{DomainError, RepositoryError};

const INBOX: &str = "notification.inbox";

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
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
