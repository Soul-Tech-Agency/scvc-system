#[macro_use]
mod numbering;

pub mod company_fiscal_repository;
pub mod correction_writes;
pub mod customer_tax_profile_repository;
pub mod export;
pub mod fiscal_profile_repository;
pub mod import_repository;
pub mod invoice_repository;
pub mod note_maintenance;
pub mod note_writes;
pub mod notes_being_sent;
pub mod partner_tax_profile_repository;
pub mod product_tax_repository;
pub mod public_queries;
#[cfg(test)]
mod stored_values_tests;
pub mod tax_rule_repository;
pub mod ticket_writes;
pub mod voiding_writes;
pub mod write_idempotency;

use shared_kernel::{DomainError, RepositoryError};

const INBOX: &str = "fiscal.inbox";

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn conflict(table: &str) -> RepositoryError {
    RepositoryError::Conflict(table.to_string())
}

#[cfg(test)]
pub(crate) mod testing {
    use shared_kernel::Caller;
    use shared_kernel::events::ActionPerformed;
    use sqlx::PgPool;
    use uuid::Uuid;

    pub async fn version_rules(pool: &PgPool) {
        sqlx::query(
            "INSERT INTO fiscal.tax_rule_versions
               (id, company_id, rule_id, nature, cfop, taxes, additional_info, created_at)
             SELECT id, company_id, id, nature, cfop, taxes, additional_info, created_at
             FROM fiscal.tax_rules r
             WHERE NOT EXISTS (SELECT 1 FROM fiscal.tax_rule_versions v WHERE v.id = r.id)",
        )
        .execute(pool)
        .await
        .unwrap();
    }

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
        ActionPerformed::new(&Caller::system(None), "fiscal.test", "test", entity_id)
    }
}
