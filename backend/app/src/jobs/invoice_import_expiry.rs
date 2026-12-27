use std::sync::Arc;

use super::{AFTER_STARTUP, HOUR, Job};
use crate::adapters::{ChecksPool, fiscal_ports};

pub fn job(
    gateways: fiscal::FiscalGateways,
    file_storage: Arc<dyn shared_kernel::storage::FileStorage>,
) -> Job {
    Job::new(
        "invoice_import_expiry",
        AFTER_STARTUP,
        HOUR,
        move |pool, _request_id| {
            let ports = fiscal_ports(&pool, &ChecksPool::new(&pool));
            let gateways = gateways.clone();
            let file_storage = file_storage.clone();
            Box::pin(async move {
                fiscal::expire_invoice_imports(pool, ports, gateways, file_storage)
                    .await
                    .map(|()| 0)
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::InMemoryFileStorage;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;

    async fn key(pool: &PgPool, company_id: Uuid, revoked: bool, permission: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO auth.integration_keys
               (id, company_id, name, secret_hash, last_four, permissions, created_by, created_at, revoked_at)
             VALUES ($1, $2, $3, 'hash', 'abcd', ARRAY[$6], $4, now(),
                     CASE WHEN $5 THEN now() END)",
        )
        .bind(id)
        .bind(company_id)
        .bind(format!("key {id}"))
        .bind(Uuid::now_v7())
        .bind(revoked)
        .bind(permission)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn open_batch(pool: &PgPool, company_id: Uuid, key_id: Uuid) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.invoice_imports
               (id, company_id, created_by_kind, created_by, status, created_at, expires_at)
             VALUES ($1, $2, 'integration', $3, 'open', now(), now() + interval '1 day')",
        )
        .bind(id)
        .bind(company_id)
        .bind(key_id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn status(pool: &PgPool, id: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM fiscal.invoice_imports WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn the_batch_of_a_revoked_key_is_discarded_and_its_slot_freed(pool: PgPool) {
        auth::migrate(&pool).await.unwrap();
        fiscal::migrate(&pool).await.unwrap();
        let company = Uuid::now_v7();
        let revoked = key(&pool, company, true, "invoice_import:create").await;
        let live = key(&pool, company, false, "invoice:create").await;
        let revoked_batch = open_batch(&pool, company, revoked).await;
        let live_batch = open_batch(&pool, company, live).await;
        let gateways = fiscal::FiscalGateways::new([7; 32]).unwrap();

        fiscal::expire_invoice_imports(
            pool.clone(),
            fiscal_ports(&pool, &ChecksPool::new(&pool)),
            gateways,
            Arc::new(InMemoryFileStorage::default()),
        )
        .await
        .unwrap();

        assert_eq!(status(&pool, revoked_batch).await, "discarded");
        assert_eq!(status(&pool, live_batch).await, "open");
        let open: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM fiscal.invoice_imports
             WHERE company_id = $1 AND created_by_kind = 'integration' AND status = 'open'",
        )
        .bind(company)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(open, 1);
    }
}
