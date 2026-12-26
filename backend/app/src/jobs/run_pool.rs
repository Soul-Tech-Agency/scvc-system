use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

/// The connection of the lock, and those the usecase of a quick job takes at the same time.
const CONNECTIONS: u32 = 4;
const CLOSE_WITHIN: Duration = Duration::from_secs(5);

/// The connections of one run that may be cut. They carry the run's own name, so cutting the run
/// ends all of them in Postgres, and only them: dropping the run alone leaves a statement running
/// there, with its transaction and its locks, until it finishes by itself.
pub(super) struct RunPool {
    pool: PgPool,
    name: String,
}

impl RunPool {
    pub(super) fn new(pool: &PgPool, request_id: Uuid) -> Self {
        let name = format!("scvc-job-{request_id}");
        let options = pool.connect_options().as_ref().clone();
        Self {
            pool: PgPoolOptions::new()
                .max_connections(CONNECTIONS)
                .acquire_timeout(pool.options().get_acquire_timeout())
                .connect_lazy_with(options.application_name(&name)),
            name,
        }
    }

    pub(super) fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub(super) async fn close(self) {
        let _ = tokio::time::timeout(CLOSE_WITHIN, self.pool.close()).await;
    }

    /// Waits for each connection to end, so the locks are free when this returns.
    pub(super) async fn cut(self, main: &PgPool) {
        let closing = self.pool.close();
        let ended = sqlx::query(
            "SELECT pg_terminate_backend(pid, $2) FROM pg_stat_activity
             WHERE application_name = $1 AND pid <> pg_backend_pid()",
        )
        .bind(&self.name)
        .bind(CLOSE_WITHIN.as_millis() as i64)
        .execute(main)
        .await;
        if let Err(error) = ended {
            tracing::error!(error = %error, "the connections of a cut job could not be ended");
        }
        let _ = tokio::time::timeout(CLOSE_WITHIN, closing).await;
    }
}
