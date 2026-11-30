pub mod camera_repository;
pub mod export;
pub mod stream_event_repository;

use shared_kernel::{DomainError, RepositoryError};

const INBOX: &str = "monitoring.inbox";
const STREAM_EVENT_LOCK_CLASS: i32 = 0x4D4F_0001;

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

macro_rules! latest_state {
    ($camera:literal) => {
        concat!(
            "SELECT e.id, e.kind, e.occurred_at FROM monitoring.camera_stream_events e
             WHERE e.camera_id = ",
            $camera,
            " AND e.kind IN ('publish_started', 'publish_stopped')
             ORDER BY e.occurred_at DESC, e.id DESC LIMIT 1"
        )
    };
}

macro_rules! latest_rejection_of {
    ($camera:literal, $reason:literal) => {
        concat!(
            "SELECT e.id, e.reason, e.codec, e.occurred_at FROM monitoring.camera_stream_events e
             WHERE e.camera_id = ",
            $camera,
            " AND e.kind = 'publish_rejected' AND e.reason = '",
            $reason,
            "'
             ORDER BY e.occurred_at DESC, e.id DESC LIMIT 1"
        )
    };
}

pub(crate) use latest_rejection_of;
pub(crate) use latest_state;

async fn lock_camera(
    conn: &mut sqlx::PgConnection,
    camera_id: uuid::Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2::text))")
        .bind(STREAM_EVENT_LOCK_CLASS)
        .bind(camera_id)
        .execute(conn)
        .await?;
    Ok(())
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

    pub async fn outbox_actions(pool: &PgPool) -> Vec<serde_json::Value> {
        sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed' ORDER BY id",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }
}
