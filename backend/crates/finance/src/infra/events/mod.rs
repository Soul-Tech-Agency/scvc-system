use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

pub fn subscribers(_pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    Vec::new()
}
