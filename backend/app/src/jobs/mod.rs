mod audit_partitions;
mod audit_ungroup;
mod auth_cleanup;
mod notification_retention;
mod scheduled_user_purges;
mod ticket_alerts;
mod ticket_stock;
mod unconfirmed_users;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use sqlx::Postgres;
use sqlx::pool::PoolConnection;
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub use audit_partitions::AuditPartitionsJob;
pub use audit_ungroup::AuditUngroupJob;
pub use auth_cleanup::AuthCleanupJob;
pub use notification_retention::NotificationRetentionJob;
pub use scheduled_user_purges::ScheduledUserPurgesJob;
pub use ticket_alerts::TicketAlertsJob;
pub use ticket_stock::TicketStockJob;
pub use unconfirmed_users::UnconfirmedUsersJob;

pub const DAILY: Duration = Duration::from_secs(24 * 60 * 60);
pub const HOURLY: Duration = Duration::from_secs(60 * 60);
pub const EVERY_MINUTE: Duration = Duration::from_secs(60);

#[async_trait]
pub trait Job: Send + Sync {
    fn name(&self) -> &'static str;
    fn lock_key(&self) -> i64;
    fn period(&self) -> Duration;
    fn runs_at_startup(&self) -> bool {
        false
    }
    async fn run(&self) -> Result<String, UseCaseError>;
}

pub fn spawn(
    pool: PgPool,
    jobs: Vec<Arc<dyn Job>>,
    shutdown: watch::Receiver<bool>,
) -> Vec<JoinHandle<()>> {
    jobs.into_iter()
        .map(|job| {
            let pool = pool.clone();
            let mut shutdown = shutdown.clone();
            tokio::spawn(async move {
                let mut interval = tokio::time::interval_at(first_tick(job.as_ref()), job.period());
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                loop {
                    tokio::select! {
                        _ = shutdown.changed() => break,
                        _ = interval.tick() => run_once(&pool, job.as_ref()).await,
                    }
                }
            })
        })
        .collect()
}

fn first_tick(job: &dyn Job) -> tokio::time::Instant {
    let now = tokio::time::Instant::now();
    if job.runs_at_startup() {
        now + job.period()
    } else {
        now
    }
}

pub async fn run_once(pool: &PgPool, job: &dyn Job) {
    let mut conn = match pool.acquire().await {
        Ok(conn) => conn,
        Err(error) => {
            tracing::error!(job = job.name(), error = %error, "job could not get a connection");
            return;
        }
    };
    match try_lock(&mut conn, job.lock_key()).await {
        Ok(true) => {}
        Ok(false) => {
            tracing::debug!(job = job.name(), "job is running elsewhere, skipped");
            return;
        }
        Err(error) => {
            tracing::error!(job = job.name(), error = %error, "job could not take its lock");
            return;
        }
    }

    match job.run().await {
        Ok(outcome) => tracing::info!(job = job.name(), outcome, "job finished"),
        Err(error) => tracing::error!(job = job.name(), error = %error, "job failed"),
    }

    if let Err(error) = unlock(&mut conn, job.lock_key()).await {
        tracing::error!(job = job.name(), error = %error, "job could not release its lock");
        drop(conn.detach());
    }
}

pub async fn run_required(pool: &PgPool, job: &dyn Job) -> Result<String, JobError> {
    let mut conn = pool.acquire().await?;
    lock(&mut conn, job.lock_key()).await?;
    let outcome = job.run().await;
    if let Err(error) = unlock(&mut conn, job.lock_key()).await {
        tracing::error!(job = job.name(), error = %error, "job could not release its lock");
        drop(conn.detach());
    }
    Ok(outcome?)
}

#[derive(Debug, thiserror::Error)]
pub enum JobError {
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    UseCase(#[from] UseCaseError),
}

async fn lock(conn: &mut PoolConnection<Postgres>, key: i64) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(key)
        .execute(&mut **conn)
        .await?;
    Ok(())
}

async fn try_lock(conn: &mut PoolConnection<Postgres>, key: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(key)
        .fetch_one(&mut **conn)
        .await
}

async fn unlock(conn: &mut PoolConnection<Postgres>, key: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT pg_advisory_unlock($1)")
        .bind(key)
        .fetch_one(&mut **conn)
        .await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    struct Counter {
        runs: AtomicUsize,
    }

    #[async_trait]
    impl Job for Counter {
        fn name(&self) -> &'static str {
            "counter"
        }

        fn lock_key(&self) -> i64 {
            42
        }

        fn period(&self) -> Duration {
            DAILY
        }

        async fn run(&self) -> Result<String, UseCaseError> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            Ok("done".into())
        }
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn runs_when_the_lock_is_free_and_releases_it(pool: PgPool) {
        let job = Counter {
            runs: AtomicUsize::new(0),
        };

        run_once(&pool, &job).await;
        run_once(&pool, &job).await;

        assert_eq!(job.runs.load(Ordering::SeqCst), 2);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn run_required_runs_and_releases_the_lock(pool: PgPool) {
        let job = Counter {
            runs: AtomicUsize::new(0),
        };

        assert_eq!(run_required(&pool, &job).await.unwrap(), "done");

        assert_eq!(job.runs.load(Ordering::SeqCst), 1);
        let mut other = pool.acquire().await.unwrap();
        assert!(try_lock(&mut other, 42).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn run_required_waits_for_the_lock(pool: PgPool) {
        let job = Arc::new(Counter {
            runs: AtomicUsize::new(0),
        });
        let mut holder = pool.acquire().await.unwrap();
        assert!(try_lock(&mut holder, 42).await.unwrap());
        let waiting = {
            let pool = pool.clone();
            let job = job.clone();
            tokio::spawn(async move { run_required(&pool, job.as_ref()).await.is_ok() })
        };
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(job.runs.load(Ordering::SeqCst), 0);

        unlock(&mut holder, 42).await.unwrap();

        assert!(waiting.await.unwrap());
        assert_eq!(job.runs.load(Ordering::SeqCst), 1);
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn skips_when_another_instance_holds_the_lock(pool: PgPool) {
        let job = Counter {
            runs: AtomicUsize::new(0),
        };
        let mut holder = pool.acquire().await.unwrap();
        assert!(try_lock(&mut holder, 42).await.unwrap());

        run_once(&pool, &job).await;

        assert_eq!(job.runs.load(Ordering::SeqCst), 0);
    }
}

#[cfg(test)]
mod qa_tests {
    use super::*;

    struct Failing;

    #[async_trait]
    impl Job for Failing {
        fn name(&self) -> &'static str {
            "failing"
        }

        fn lock_key(&self) -> i64 {
            43
        }

        fn period(&self) -> Duration {
            DAILY
        }

        async fn run(&self) -> Result<String, UseCaseError> {
            Err(UseCaseError::NotFound("thing"))
        }
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn run_required_returns_the_failure_and_releases_the_lock(pool: PgPool) {
        let result = run_required(&pool, &Failing).await;

        assert!(matches!(
            result,
            Err(JobError::UseCase(UseCaseError::NotFound("thing")))
        ));
        let mut other = pool.acquire().await.unwrap();
        assert!(try_lock(&mut other, 43).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn a_failed_run_still_releases_the_lock(pool: PgPool) {
        run_once(&pool, &Failing).await;

        let mut other = pool.acquire().await.unwrap();
        assert!(try_lock(&mut other, 43).await.unwrap());
    }

    #[tokio::test]
    async fn each_job_has_its_own_lock_key() {
        let keys = [
            AuthCleanupJob::new(lazy_pool(), auth_cleanup_usecase()).lock_key(),
            UnconfirmedUsersJob::new(unconfirmed_usecase()).lock_key(),
            AuditPartitionsJob::new(audit::ensure_partitions_usecase(lazy_pool())).lock_key(),
            AuditUngroupJob::new(audit::ungroup_purged_users_usecase(lazy_pool())).lock_key(),
            TicketStockJob::new(weighing::request_ticket_stock_usecase(lazy_pool())).lock_key(),
            TicketAlertsJob::new(weighing::alert_awaiting_tickets_usecase(lazy_pool())).lock_key(),
            NotificationRetentionJob::new(notification::purge_old_deliveries_usecase(lazy_pool()))
                .lock_key(),
            ScheduledUserPurgesJob::new(party::start_scheduled_user_purges_usecase(
                lazy_pool(),
                crate::permission_catalog(),
            ))
            .lock_key(),
        ];
        let unique: std::collections::BTreeSet<i64> = keys.into_iter().collect();
        assert_eq!(unique.len(), keys.len());
        assert!(keys.contains(&0x5343_5643_0004));
        assert!(keys.contains(&0x5343_5643_0005));
        assert!(keys.contains(&0x5343_5643_0006));
    }

    #[tokio::test]
    async fn a_job_run_at_startup_waits_a_whole_period_for_its_first_tick() {
        let audit = AuditPartitionsJob::new(audit::ensure_partitions_usecase(lazy_pool()));
        let unconfirmed = UnconfirmedUsersJob::new(unconfirmed_usecase());
        let now = tokio::time::Instant::now();

        assert!(audit.runs_at_startup());
        assert!(first_tick(&audit) >= now + DAILY);
        assert!(!unconfirmed.runs_at_startup());
        assert!(first_tick(&unconfirmed) < now + Duration::from_secs(1));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn audit_partitions_run_at_startup_after_the_migration(pool: PgPool) {
        audit::migrate(&pool).await.unwrap();
        let job = AuditPartitionsJob::new(audit::ensure_partitions_usecase(pool.clone()));

        let first = run_required(&pool, &job).await.unwrap();
        let second = run_required(&pool, &job).await.unwrap();

        assert_ne!(first, "created 0 partitions");
        assert_eq!(second, "created 0 partitions");
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn audit_ungroup_runs_at_startup_and_again_changes_nothing(pool: PgPool) {
        audit::migrate(&pool).await.unwrap();
        let job = AuditUngroupJob::new(audit::ungroup_purged_users_usecase(pool.clone()));

        let first = run_required(&pool, &job).await.unwrap();
        let second = run_required(&pool, &job).await.unwrap();

        assert_eq!(first, second);
        assert_eq!(
            second,
            "ungrouped 0 users and 0 partners, 0 request records, 0 change records; skipped 0"
        );
    }

    fn lazy_pool() -> PgPool {
        PgPool::connect_lazy("postgres://localhost/unused").unwrap()
    }

    fn auth_cleanup_usecase() -> auth::CleanUpUseCase {
        auth::clean_up_usecase(lazy_pool())
    }

    fn unconfirmed_usecase() -> party::PurgeUnconfirmedUsersUseCase {
        party::purge_unconfirmed_users_usecase(lazy_pool())
    }
}
