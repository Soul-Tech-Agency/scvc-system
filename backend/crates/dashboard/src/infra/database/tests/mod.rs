mod http;
mod layouts;
mod qa;

use std::sync::Arc;

use sqlx::PgPool;

use super::PgLayoutRepository;

pub(super) fn repository(pool: &PgPool) -> Arc<PgLayoutRepository> {
    Arc::new(PgLayoutRepository::new(pool.clone()))
}

pub(super) async fn outbox_actions(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT payload->'payload'->>'action' FROM outbox.events WHERE event_type = 'ActionPerformed' ORDER BY created_at, id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}
