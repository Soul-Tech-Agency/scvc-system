#[cfg(test)]
mod amount_migration_tests;
pub mod change_record_repository;
pub mod entity_changes;
pub mod export;
pub mod partition_repository;
pub mod partitions;
pub mod purged_subject_repository;
pub mod request_record_repository;

use shared_kernel::{DomainError, RepositoryError};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::enterprise::value_objects::purged_subject::{PurgedSubject, SubjectKind, subject_hash};

const INBOX: &str = "audit.inbox";

const PURGES_LOCK: i64 = 0x6175_6469_745f_7075;

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

async fn wait_for_purges(conn: &mut PgConnection) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock_shared($1)")
        .bind(PURGES_LOCK)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn hold_purges(conn: &mut PgConnection) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(PURGES_LOCK)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn purged_among(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<Vec<PurgedSubject>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let hashes: Vec<(Uuid, Vec<u8>)> = ids.iter().map(|id| (*id, subject_hash(*id))).collect();
    let rows: Vec<(Vec<u8>, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT subject_hash, kind, replacement_id FROM audit.purged_subjects
         WHERE subject_hash = ANY($1)",
    )
    .bind(
        hashes
            .iter()
            .map(|(_, hash)| hash.clone())
            .collect::<Vec<_>>(),
    )
    .fetch_all(&mut *conn)
    .await?;

    rows.into_iter()
        .filter_map(|(hash, kind, replacement_id)| {
            hashes
                .iter()
                .find(|(_, candidate)| *candidate == hash)
                .map(|(id, _)| (*id, kind, replacement_id))
        })
        .map(|(id, kind, replacement_id)| {
            let kind: SubjectKind = kind.parse().map_err(corrupt)?;
            PurgedSubject::restore(kind, id, replacement_id).map_err(corrupt)
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod testing {
    use serde_json::Value;
    use sqlx::PgPool;

    pub async fn migrate(pool: &PgPool) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(pool).await.unwrap();
        crate::migrate(pool).await.unwrap();
    }

    pub async fn outbox_payloads(pool: &PgPool, event_type: &str) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload -> 'payload' FROM outbox.events WHERE event_type = $1 ORDER BY created_at",
        )
        .bind(event_type)
        .fetch_all(pool)
        .await
        .unwrap()
    }
}
