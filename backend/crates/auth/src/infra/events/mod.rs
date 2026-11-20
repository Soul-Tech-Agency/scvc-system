use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::config::AuthConfig;

pub(crate) fn subscribers(pool: PgPool, config: AuthConfig) -> Vec<Arc<dyn EventSubscriber>> {
    let _ = (pool, config.code_secret(), config.log_codes());
    todo!()
}
