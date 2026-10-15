mod audit_partitions;
mod auth_clean_up;
mod unconfirmed_users;

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use shared_kernel::UseCaseError;
use sqlx::PgPool;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::Instrument;
use uuid::Uuid;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const AFTER_STARTUP: Duration = Duration::from_secs(60);

type Run =
    fn(PgPool, Option<Uuid>) -> Pin<Box<dyn Future<Output = Result<usize, UseCaseError>> + Send>>;

pub struct Job {
    name: &'static str,
    first_run_after: Duration,
    every: Duration,
    run: Run,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ran(usize),
    Skipped,
    Failed,
}

impl Job {
    fn lock_key(&self) -> i64 {
        lock_key(self.name)
    }
}

const fn lock_key(name: &str) -> i64 {
    let bytes = name.as_bytes();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        index += 1;
    }
    hash as i64
}

pub fn all() -> Vec<Job> {
    vec![
        audit_partitions::job(),
        unconfirmed_users::job(),
        auth_clean_up::job(),
    ]
}

pub fn start(pool: PgPool, jobs: Vec<Job>, shutdown: CancellationToken) -> Vec<JoinHandle<()>> {
    jobs.into_iter()
        .map(|job| tokio::spawn(schedule(pool.clone(), job, shutdown.clone())))
        .collect()
}

async fn schedule(pool: PgPool, job: Job, shutdown: CancellationToken) {
    let mut wait = job.first_run_after;
    loop {
        tokio::select! {
            _ = shutdown.cancelled() => break,
            _ = tokio::time::sleep(wait) => {}
        }
        run_once(&pool, &job).await;
        wait = job.every;
    }
    tracing::info!(job = job.name, "job stopped");
}

pub async fn run_once(pool: &PgPool, job: &Job) -> Outcome {
    let request_id = Uuid::now_v7();
    let span = tracing::info_span!("job", job = job.name, request_id = %request_id);

    async {
        let mut connection = match pool.acquire().await {
            Ok(connection) => connection,
            Err(error) => {
                tracing::error!(error = %error, "job could not get a connection");
                return Outcome::Failed;
            }
        };
        let locked = sqlx::query_scalar::<_, bool>("SELECT pg_try_advisory_lock($1)")
            .bind(job.lock_key())
            .fetch_one(&mut *connection)
            .await;
        match locked {
            Ok(true) => {}
            Ok(false) => {
                tracing::info!("job skipped: another instance is running it");
                return Outcome::Skipped;
            }
            Err(error) => {
                tracing::error!(error = %error, "job could not take its lock");
                return Outcome::Failed;
            }
        }

        let outcome = match tokio::spawn((job.run)(pool.clone(), Some(request_id))).await {
            Ok(Ok(count)) => {
                tracing::info!(count, "job finished");
                Outcome::Ran(count)
            }
            Ok(Err(error)) => {
                tracing::error!(error = %error, "job failed");
                Outcome::Failed
            }
            Err(error) => {
                tracing::error!(error = %error, "job panicked");
                Outcome::Failed
            }
        };

        let unlocked = sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(job.lock_key())
            .execute(&mut *connection)
            .await;
        if let Err(error) = unlocked {
            tracing::error!(error = %error, "job could not release its lock; closing the connection");
            let _ = connection.close().await;
        }
        outcome
    }
    .instrument(span)
    .await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    static RUNS: AtomicUsize = AtomicUsize::new(0);

    fn counting_job(name: &'static str) -> Job {
        Job {
            name,
            first_run_after: Duration::ZERO,
            every: DAY,
            run: |_, _| {
                Box::pin(async {
                    RUNS.fetch_add(1, Ordering::SeqCst);
                    Ok(7)
                })
            },
        }
    }

    fn failing_job() -> Job {
        Job {
            name: "test.failing",
            first_run_after: Duration::ZERO,
            every: DAY,
            run: |_, _| Box::pin(async { Err(UseCaseError::Forbidden("system")) }),
        }
    }

    fn panicking_job(name: &'static str, every: Duration) -> Job {
        Job {
            name,
            first_run_after: Duration::ZERO,
            every,
            run: |_, _| {
                Box::pin(async {
                    PANICS.fetch_add(1, Ordering::SeqCst);
                    panic!("a job that panics")
                })
            },
        }
    }

    static PANICS: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn every_job_has_its_own_lock_key() {
        let keys: std::collections::HashSet<i64> = all().iter().map(Job::lock_key).collect();

        assert_eq!(keys.len(), all().len());
        assert_eq!(lock_key("same"), lock_key("same"));
        assert_ne!(lock_key("one"), lock_key("other"));
    }

    #[test]
    fn the_daily_jobs_run_once_a_day() {
        let jobs = all();
        let names: Vec<&str> = jobs.iter().map(|job| job.name).collect();

        assert_eq!(
            names,
            ["audit_partitions", "unconfirmed_users", "auth_clean_up"]
        );
        assert!(jobs.iter().all(|job| job.every == DAY));
    }

    #[test]
    fn the_audit_partitions_run_at_startup_and_the_other_daily_jobs_one_minute_after() {
        for job in all() {
            let first_run_after = if job.name == "audit_partitions" {
                Duration::ZERO
            } else {
                Duration::from_secs(60)
            };
            assert_eq!(job.first_run_after, first_run_after, "{}", job.name);
            assert_eq!(job.every, Duration::from_secs(24 * 60 * 60), "{}", job.name);
        }
    }

    #[sqlx::test]
    async fn the_jobs_of_the_modules_run_their_usecases_as_the_system(pool: PgPool) {
        auth::migrate(&pool).await.unwrap();
        party::migrate(&pool).await.unwrap();
        audit::migrate(&pool).await.unwrap();

        for job in all() {
            let expected = if job.name == "audit_partitions" {
                Outcome::Ran(6)
            } else {
                Outcome::Ran(0)
            };
            assert_eq!(run_once(&pool, &job).await, expected, "{}", job.name);
        }
    }

    #[sqlx::test]
    async fn a_run_takes_the_lock_runs_the_job_and_releases_it(pool: PgPool) {
        let job = counting_job("test.runs");
        let before = RUNS.load(Ordering::SeqCst);

        assert_eq!(run_once(&pool, &job).await, Outcome::Ran(7));
        assert_eq!(run_once(&pool, &job).await, Outcome::Ran(7));

        assert!(RUNS.load(Ordering::SeqCst) >= before + 2);
    }

    #[sqlx::test]
    async fn a_run_is_skipped_while_another_instance_holds_the_lock(pool: PgPool) {
        let job = counting_job("test.skipped");
        let mut other_instance = pool.acquire().await.unwrap();
        sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(job.lock_key())
            .execute(&mut *other_instance)
            .await
            .unwrap();

        assert_eq!(run_once(&pool, &job).await, Outcome::Skipped);

        sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(job.lock_key())
            .execute(&mut *other_instance)
            .await
            .unwrap();
        assert_eq!(run_once(&pool, &job).await, Outcome::Ran(7));
    }

    #[sqlx::test]
    async fn a_failed_run_releases_the_lock(pool: PgPool) {
        let job = failing_job();

        assert_eq!(run_once(&pool, &job).await, Outcome::Failed);

        let mut other_instance = pool.acquire().await.unwrap();
        let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
            .bind(job.lock_key())
            .fetch_one(&mut *other_instance)
            .await
            .unwrap();
        assert!(locked);
    }

    #[sqlx::test]
    async fn a_panicking_run_fails_and_releases_the_lock(pool: PgPool) {
        let job = panicking_job("test.panics_once", DAY);

        assert_eq!(run_once(&pool, &job).await, Outcome::Failed);

        let mut other_instance = pool.acquire().await.unwrap();
        let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
            .bind(job.lock_key())
            .fetch_one(&mut *other_instance)
            .await
            .unwrap();
        assert!(locked);
    }

    #[sqlx::test]
    async fn a_panicking_job_keeps_its_schedule(pool: PgPool) {
        let shutdown = CancellationToken::new();
        let before = PANICS.load(Ordering::SeqCst);
        let handles = start(
            pool,
            vec![panicking_job(
                "test.panics_on_schedule",
                Duration::from_millis(10),
            )],
            shutdown.clone(),
        );

        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while PANICS.load(Ordering::SeqCst) < before + 3 {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the schedule stopped"
            );
            tokio::task::yield_now().await;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        shutdown.cancel();

        for handle in handles {
            tokio::time::timeout(Duration::from_secs(5), handle)
                .await
                .unwrap()
                .unwrap();
        }
    }

    #[sqlx::test]
    async fn a_scheduled_job_stops_on_shutdown(pool: PgPool) {
        let shutdown = CancellationToken::new();
        let mut job = counting_job("test.scheduled");
        job.first_run_after = DAY;
        let handles = start(pool, vec![job], shutdown.clone());

        shutdown.cancel();

        for handle in handles {
            tokio::time::timeout(Duration::from_secs(5), handle)
                .await
                .unwrap()
                .unwrap();
        }
    }
}
