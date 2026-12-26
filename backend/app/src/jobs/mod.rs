mod audit_partitions;
mod auth_clean_up;
mod awaiting_alerts;
mod certificate_expiry;
mod company_exports;
mod employee_terminations;
mod expired_documents;
mod expired_exports;
mod expired_statements;
mod fiscal_note_snapshots;
mod fiscal_retention;
mod invoice_files_move;
mod invoice_import_expiry;
mod invoice_import_zips;
mod notes_in_processing;
mod request_keys;
mod salary_launch;
mod scale_auto_reversal_summaries;
mod scale_removals;
mod scheduled_company_purges;
mod stream_event_cleanup;
mod stream_watch;
mod ticket_alerts;
mod ticket_reposts;
mod ticket_stock;
mod unconfirmed_users;
pub mod upload_sessions;

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use shared_kernel::UseCaseError;
use sqlx::PgPool;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::Instrument;
use uuid::Uuid;

use crate::config::Config;
use crate::gateways::Gateways;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const AFTER_STARTUP: Duration = MINUTE;
const REPEATED_FAILURE_LOG_EVERY: Duration = MINUTE;

type RunFuture = Pin<Box<dyn Future<Output = Result<usize, UseCaseError>> + Send>>;
type Run = Arc<dyn Fn(PgPool, Option<Uuid>) -> RunFuture + Send + Sync>;

pub struct Job {
    name: &'static str,
    first_run_after: Duration,
    every: Duration,
    /// Runs once after `first_run_after` and is not rescheduled.
    once: bool,
    /// Logs a success at debug and a repeated failure at most once a minute.
    quiet: Option<Mutex<FailureLog>>,
    run: Run,
}

#[derive(Debug, Default)]
struct FailureLog {
    last_logged: Option<Instant>,
}

impl FailureLog {
    fn failed(&mut self, now: Instant) -> bool {
        let log = self
            .last_logged
            .is_none_or(|last| now.duration_since(last) >= REPEATED_FAILURE_LOG_EVERY);
        if log {
            self.last_logged = Some(now);
        }
        log
    }

    fn succeeded(&mut self) -> bool {
        self.last_logged.take().is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ran(usize),
    Skipped,
    Failed,
}

impl Job {
    fn new(
        name: &'static str,
        first_run_after: Duration,
        every: Duration,
        run: impl Fn(PgPool, Option<Uuid>) -> RunFuture + Send + Sync + 'static,
    ) -> Self {
        Self {
            name,
            first_run_after,
            every,
            once: false,
            quiet: None,
            run: Arc::new(run),
        }
    }

    fn once(mut self) -> Self {
        self.once = true;
        self
    }

    fn quiet(mut self) -> Self {
        self.quiet = Some(Mutex::new(FailureLog::default()));
        self
    }

    fn lock_key(&self) -> i64 {
        lock_key(self.name)
    }

    fn finished(&self, count: usize) {
        match &self.quiet {
            None => tracing::info!(count, "job finished"),
            Some(log)
                if log
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .succeeded() =>
            {
                tracing::info!(count, "job recovered");
            }
            Some(_) => tracing::debug!(count, "job finished"),
        }
    }

    fn reports_failure(&self) -> bool {
        self.quiet.as_ref().is_none_or(|log| {
            log.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .failed(Instant::now())
        })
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

pub fn all(
    gateways: &Gateways,
    awaiting_alert_mode: weighing::AwaitingAlertMode,
    fiscal_retention_purge_enabled: bool,
    cameras_enabled: bool,
) -> Vec<Job> {
    let mut jobs = vec![
        audit_partitions::job(),
        unconfirmed_users::job(),
        auth_clean_up::job(),
        request_keys::job(),
        ticket_stock::job(),
        ticket_reposts::job(),
        scale_removals::job(),
        scale_auto_reversal_summaries::job(chrono::Utc::now()),
        scale_auto_reversal_summaries::at_startup(),
        match awaiting_alert_mode {
            weighing::AwaitingAlertMode::Hourly => ticket_alerts::job(),
            weighing::AwaitingAlertMode::Immediate => awaiting_alerts::job(),
        },
        certificate_expiry::job(chrono::Utc::now()),
        scheduled_company_purges::job(),
        company_exports::job(gateways.file_storage.clone()),
        expired_exports::job(gateways.file_storage.clone()),
        expired_documents::job(gateways.file_storage.clone()),
        expired_statements::job(),
        upload_sessions::job(gateways.file_storage.clone()),
        salary_launch::daily(chrono::Utc::now()),
        salary_launch::at_startup(),
        employee_terminations::daily(chrono::Utc::now()),
        employee_terminations::at_startup(),
    ];
    if cameras_enabled {
        jobs.push(stream_event_cleanup::job(chrono::Utc::now()));
    }
    if let Some(fiscal) = &gateways.fiscal {
        jobs.push(notes_in_processing::job(fiscal.clone()));
        jobs.push(invoice_import_zips::job(
            fiscal.clone(),
            gateways.file_storage.clone(),
        ));
        jobs.push(invoice_import_expiry::job(
            fiscal.clone(),
            gateways.file_storage.clone(),
        ));
        jobs.push(invoice_files_move::job(gateways.file_storage.clone()));
        jobs.push(fiscal_note_snapshots::job());
        if fiscal_retention_purge_enabled {
            jobs.push(fiscal_retention::job(gateways.file_storage.clone(), true));
        }
    }
    jobs
}

pub fn stream_watch(watch: Arc<monitoring::StreamWatch>) -> Job {
    stream_watch::job(watch)
}

pub fn camera_stream_watch(pool: &PgPool, config: &Config, gateways: &Gateways) -> Option<Job> {
    let (Some(media), Some(media_server)) = (config.cameras(), &gateways.media_server) else {
        return None;
    };
    Some(stream_watch(Arc::new(monitoring::StreamWatch::new(
        pool.clone(),
        &media.settings,
        media_server.clone(),
    ))))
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
        if job.once {
            break;
        }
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
                job.finished(count);
                Outcome::Ran(count)
            }
            Ok(Err(error)) if job.reports_failure() => {
                tracing::error!(error = %error, "job failed");
                Outcome::Failed
            }
            Ok(Err(error)) => {
                tracing::debug!(error = %error, "job failed");
                Outcome::Failed
            }
            Err(error) if job.reports_failure() => {
                tracing::error!(error = %error, "job panicked");
                Outcome::Failed
            }
            Err(error) => {
                tracing::debug!(error = %error, "job panicked");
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
        Job::new(name, Duration::ZERO, DAY, |_, _| {
            Box::pin(async {
                RUNS.fetch_add(1, Ordering::SeqCst);
                Ok(7)
            })
        })
    }

    fn failing_job() -> Job {
        Job::new("test.failing", Duration::ZERO, DAY, |_, _| {
            Box::pin(async { Err(UseCaseError::Forbidden("system")) })
        })
    }

    fn panicking_job(name: &'static str, every: Duration) -> Job {
        Job::new(name, Duration::ZERO, every, |_, _| {
            Box::pin(async {
                PANICS.fetch_add(1, Ordering::SeqCst);
                panic!("a job that panics")
            })
        })
    }

    static PANICS: AtomicUsize = AtomicUsize::new(0);

    const HOURLY: weighing::AwaitingAlertMode = weighing::AwaitingAlertMode::Hourly;
    const IMMEDIATE: weighing::AwaitingAlertMode = weighing::AwaitingAlertMode::Immediate;

    fn gateways() -> Gateways {
        Gateways {
            file_storage: Arc::new(crate::gateways::ScratchStorage::new("jobs")),
            fiscal: None,
            client_metadata: Arc::new(auth::HttpClientMetadataGateway::new().unwrap()),
            scale_program: Arc::new(crate::gateways::UnconfiguredScaleProgramHost),
            media_server: None,
            typesetter: shared_kernel::typeset::Typesetter::new(
                shared_kernel::typeset::DEFAULT_CONCURRENCY,
            )
            .unwrap(),
        }
    }

    #[test]
    fn every_job_has_its_own_lock_key() {
        let jobs = all(&gateways(), HOURLY, false, true);
        let keys: std::collections::HashSet<i64> = jobs.iter().map(Job::lock_key).collect();

        assert_eq!(keys.len(), jobs.len());
        assert_eq!(lock_key("same"), lock_key("same"));
        assert_ne!(lock_key("one"), lock_key("other"));
    }

    #[test]
    fn each_job_runs_on_its_own_schedule() {
        let schedule: Vec<(&str, Duration)> = all(&gateways(), HOURLY, false, true)
            .iter()
            .map(|job| (job.name, job.every))
            .collect();

        assert_eq!(
            schedule,
            [
                ("audit_partitions", DAY),
                ("unconfirmed_users", DAY),
                ("auth_clean_up", DAY),
                ("request_keys", DAY),
                ("ticket_stock", MINUTE),
                ("ticket_reposts", MINUTE),
                ("scale_removals", MINUTE),
                ("scale_auto_reversal_summaries", DAY),
                ("scale_auto_reversal_summaries_startup", DAY),
                ("ticket_alerts", HOUR),
                ("certificate_expiry", DAY),
                ("scheduled_company_purges", MINUTE),
                ("company_exports", MINUTE),
                ("expired_exports", DAY),
                ("expired_documents", DAY),
                ("expired_statements", DAY),
                ("upload_sessions", 5 * MINUTE),
                ("salary_launch", DAY),
                ("salary_launch_startup", DAY),
                ("employee_terminations", DAY),
                ("employee_terminations_startup", DAY),
                ("stream_event_cleanup", DAY),
            ]
        );
    }

    #[test]
    fn the_immediate_mode_dispatches_the_awaiting_alerts_every_minute_instead_of_the_hourly_job() {
        let schedule: Vec<(&str, Duration)> = all(&gateways(), IMMEDIATE, false, true)
            .iter()
            .filter(|job| job.name.contains("alerts"))
            .map(|job| (job.name, job.every))
            .collect();

        assert_eq!(schedule, [("awaiting_alerts", MINUTE)]);
        assert_ne!(lock_key("awaiting_alerts"), lock_key("ticket_alerts"));
    }

    #[test]
    fn the_audit_partitions_run_at_startup_the_rollout_reposts_after_five_minutes_and_the_others_after_one()
     {
        for job in all(&gateways(), HOURLY, false, true) {
            match job.name {
                "audit_partitions" => assert_eq!(job.first_run_after, Duration::ZERO),
                "certificate_expiry"
                | "scale_auto_reversal_summaries"
                | "salary_launch"
                | "employee_terminations"
                | "expired_documents"
                | "expired_statements"
                | "stream_event_cleanup" => {
                    assert!(job.first_run_after <= DAY)
                }
                "ticket_reposts" => {
                    assert_eq!(job.first_run_after, Duration::from_secs(5 * 60))
                }
                name => assert_eq!(job.first_run_after, Duration::from_secs(60), "{name}"),
            }
        }
    }

    fn camera_config(cameras_enabled: &str) -> Config {
        let variables = [
            ("DATABASE_URL", "postgres://nobody@localhost:1/none"),
            ("BIND_ADDRESS", "127.0.0.1:0"),
            ("APP_ENV", "development"),
            ("ALLOWED_ORIGINS", "http://localhost:3000"),
            (
                "AUTH_CODE_SECRET",
                "YS1kZXZlbG9wbWVudC1zZWNyZXQtb2YtYXQtbGVhc3QtMzItYnl0ZXM=",
            ),
            ("APP_NAME", "Safra"),
            (
                "CERTIFICATE_KEY",
                "eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHg=",
            ),
            ("FEATURE_CAMERAS", cameras_enabled),
            ("MEDIA_INTERNAL_BIND_ADDRESS", "127.0.0.1:0"),
            (
                "MEDIA_AUTH_SECRET",
                "3f9a1c7e5b2d8046af13c9e7d5b20864e1f7a3c9b5d20e86f4a1c7e3b9d50827",
            ),
            (
                "MEDIA_REMUX_SECRET",
                "8c2e4a6f0b1d3957ce8a2f4b6d0193e57a9c1e3f5b7d2048c6e0a2f4b8d1936e",
            ),
            (
                "MEDIA_VIEWER_TOKEN_SECRET",
                "d71b3f5a9e2c4086b1d73f5e9a0c2468fb3d5179e1a3c50d7f9b2e4a6c8013f5",
            ),
            ("MEDIA_PUBLIC_URL", "http://localhost:8889"),
            ("MEDIA_RTMP_URL", "rtmp://localhost:1935"),
            ("MEDIA_API_URL", "http://100.64.0.1:9997"),
        ];
        Config::from_lookup(|name| {
            variables
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        })
        .unwrap()
    }

    fn gateways_with_a_media_server() -> Gateways {
        Gateways {
            media_server: Some(Arc::new(
                monitoring::MediaMtxGateway::new("http://100.64.0.1:9997", None).unwrap(),
            )),
            ..gateways()
        }
    }

    fn camera_job_names(config: &Config) -> Vec<&'static str> {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        let gateways = gateways_with_a_media_server();
        all(&gateways, HOURLY, false, config.cameras_enabled)
            .into_iter()
            .chain(camera_stream_watch(&pool, config, &gateways))
            .map(|job| job.name)
            .filter(|name| ["stream_watch", "stream_event_cleanup"].contains(name))
            .collect()
    }

    #[tokio::test]
    async fn the_camera_jobs_are_not_registered_while_the_cameras_flag_is_off() {
        let off = camera_config("false");
        let mut media_but_flag_off = camera_config("true");
        media_but_flag_off.cameras_enabled = false;

        assert!(camera_job_names(&off).is_empty());
        assert!(camera_job_names(&media_but_flag_off).is_empty());
    }

    #[tokio::test]
    async fn the_camera_jobs_are_registered_while_the_cameras_flag_is_on() {
        assert_eq!(
            camera_job_names(&camera_config("true")),
            ["stream_event_cleanup", "stream_watch"]
        );
    }

    #[tokio::test]
    async fn the_stream_watch_is_one_long_lived_job_every_five_seconds_after_the_first_minute() {
        let media_server: Arc<dyn monitoring::MediaServer> =
            Arc::new(monitoring::MediaMtxGateway::new("http://100.64.0.1:9997", None).unwrap());
        let settings = monitoring::MediaSettings::new(
            "https://media.example.com",
            "rtmp://media.example.com:1935",
            &"c".repeat(64),
            &"b".repeat(64),
            false,
            None,
        )
        .unwrap();
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        let job = stream_watch(Arc::new(monitoring::StreamWatch::new(
            pool,
            &settings,
            media_server,
        )));

        assert_eq!(job.name, "stream_watch");
        assert_eq!(job.first_run_after, MINUTE);
        assert_eq!(job.every, Duration::from_secs(5));
        assert!(!job.once);
        assert!(job.quiet.is_some());
        assert!(
            all(&gateways(), HOURLY, false, true)
                .iter()
                .all(|job| job.name != "stream_watch")
        );
    }

    #[test]
    fn only_the_stream_watch_is_quiet() {
        assert!(
            all(&gateways(), HOURLY, false, true)
                .iter()
                .all(|job| job.quiet.is_none())
        );
    }

    #[test]
    fn a_quiet_job_logs_the_first_failure_then_at_most_once_a_minute() {
        let mut log = FailureLog::default();
        let start = Instant::now();

        assert!(log.failed(start));
        assert!(!log.failed(start + Duration::from_secs(5)));
        assert!(!log.failed(start + Duration::from_secs(59)));
        assert!(log.failed(start + MINUTE));
        assert!(!log.failed(start + MINUTE + Duration::from_secs(5)));
    }

    #[test]
    fn a_quiet_job_logs_the_recovery_once_and_the_next_failure_again() {
        let mut log = FailureLog::default();
        let start = Instant::now();

        assert!(!log.succeeded());
        assert!(log.failed(start));
        assert!(log.succeeded());
        assert!(!log.succeeded());
        assert!(log.failed(start + Duration::from_secs(5)));
    }

    #[test]
    fn the_notes_in_processing_are_not_checked_without_the_fiscal_gateway() {
        assert!(
            all(&gateways(), HOURLY, false, true)
                .iter()
                .all(|job| job.name != "notes_in_processing")
        );
        assert_eq!(notes_in_processing::EVERY, Duration::from_secs(5 * 60));
    }

    #[sqlx::test]
    async fn the_jobs_of_the_modules_run_their_usecases_as_the_system(pool: PgPool) {
        auth::migrate(&pool).await.unwrap();
        party::migrate(&pool).await.unwrap();
        audit::migrate(&pool).await.unwrap();
        inventory::migrate(&pool).await.unwrap();
        weighing::migrate(&pool).await.unwrap();
        farming::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        staff::migrate(&pool).await.unwrap();
        fiscal::migrate(&pool).await.unwrap();
        data_export::migrate(&pool).await.unwrap();
        monitoring::migrate(&pool).await.unwrap();
        procurement::migrate(&pool).await.unwrap();
        tasks::migrate(&pool).await.unwrap();

        let mut jobs = all(&gateways(), HOURLY, false, true);
        jobs.push(awaiting_alerts::job());
        for job in jobs {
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
