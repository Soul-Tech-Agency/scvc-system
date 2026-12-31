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
mod routine_runs;
mod run_pool;
mod salary_launch;
mod scale_auto_reversal_summaries;
mod scale_removals;
mod scheduled_company_purges;
mod stream_event_cleanup;
mod stream_watch;
mod ticket_alerts;
mod ticket_reposts;
mod ticket_stock;
mod time_clock_invitations;
mod unconfirmed_users;
#[cfg(test)]
mod unfinished_runs_tests;
pub mod upload_sessions;

use std::error::Error;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use shared_kernel::{RunFailures, UseCaseError, root_cause};
use sqlx::PgPool;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;
use tracing::Instrument;
use uuid::Uuid;

use crate::config::Config;
use crate::gateways::Gateways;
use run_pool::RunPool;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const AFTER_STARTUP: Duration = MINUTE;
const REPEATED_FAILURE_LOG_EVERY: Duration = MINUTE;
const FIRST_RETRY_AFTER: Duration = Duration::from_secs(30);
const RETRY_AT_MOST_EVERY: Duration = Duration::from_secs(30 * 60);
const RETRY_SPREAD_SECS: u64 = 30;
/// How many times a failure that is not a lost connection is tried again, about half an hour in
/// all: a defect in one record repeats itself, and must not run forever.
const RETRIES_OF_A_DEFECT: u32 = 6;
/// A quick run that takes this long is cut: the other quick jobs wait behind it.
const QUICK_RUN_AT_MOST: Duration = Duration::from_secs(2 * 60);
/// The other runs are never cut, because they may be in the middle of a file or of an answer from
/// another system. After this long they only log an error, once a run.
const EXTERNAL_RUN_EXPECTED_WITHIN: Duration = Duration::from_secs(15 * 60);
const LONG_RUN_EXPECTED_WITHIN: Duration = Duration::from_secs(2 * 60 * 60);
/// How many jobs of one lane run at once. A run holds the connection of its lock while its usecase
/// takes others from the same pool, so what all the lanes hold, plus the two outbox dispatchers,
/// must stay below `MIN_DATABASE_MAX_CONNECTIONS`.
const RUNS_PER_LANE: usize = 1;

type RunFuture = Pin<Box<dyn Future<Output = Result<usize, UseCaseError>> + Send>>;
type Run = Arc<dyn Fn(PgPool, Option<Uuid>) -> RunFuture + Send + Sync>;

/// The jobs that wait for each other. A job takes its turn before its first connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lane {
    /// Short runs that people wait for: never behind a file or another system.
    Quick,
    /// Runs that depend on another system and that people wait for.
    External,
    /// Runs that may take long, and those that may start late.
    Long,
}

struct Lanes {
    quick: Semaphore,
    external: Semaphore,
    long: Semaphore,
}

impl Lanes {
    fn new() -> Self {
        Self {
            quick: Semaphore::new(RUNS_PER_LANE),
            external: Semaphore::new(RUNS_PER_LANE),
            long: Semaphore::new(RUNS_PER_LANE),
        }
    }

    fn of(&self, job: &Job) -> &Semaphore {
        match job.lane {
            Lane::Quick => &self.quick,
            Lane::External => &self.external,
            Lane::Long => &self.long,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunLimit {
    /// The run is cut: what it had open in the database is undone and its lock is released.
    CutAfter(Duration),
    /// The run goes on, and an error is logged.
    ErrorAfter(Duration),
}

pub struct Job {
    name: &'static str,
    first_run_after: Duration,
    every: Duration,
    /// Runs after `first_run_after`, with the retries, and is not rescheduled.
    once: bool,
    lane: Lane,
    limit: RunLimit,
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
    /// Failed because the database gave no connection, or the connection was lost.
    NoConnection,
    /// Went on after some failures and left that work undone, for a cause other than a lost
    /// connection.
    Incomplete,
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
            lane: Lane::Long,
            limit: RunLimit::ErrorAfter(LONG_RUN_EXPECTED_WITHIN),
            quiet: None,
            run: Arc::new(run),
        }
    }

    fn once(mut self) -> Self {
        self.once = true;
        self
    }

    fn quick(mut self) -> Self {
        self.lane = Lane::Quick;
        self.limit = RunLimit::CutAfter(QUICK_RUN_AT_MOST);
        self
    }

    fn external(mut self) -> Self {
        self.lane = Lane::External;
        self.limit = RunLimit::ErrorAfter(EXTERNAL_RUN_EXPECTED_WITHIN);
        self
    }

    fn quiet(mut self) -> Self {
        self.quiet = Some(Mutex::new(FailureLog::default()));
        self
    }

    fn lock_key(&self) -> i64 {
        lock_key(self.name)
    }

    /// Whether the run is tried again before its next schedule: without a connection, always;
    /// after a run that left work undone, or any failure of a job that runs once, only while
    /// `defects`, those in a row, are few.
    fn tries_again(&self, outcome: Outcome, defects: u32) -> bool {
        match outcome {
            Outcome::NoConnection => true,
            Outcome::Incomplete => defects <= RETRIES_OF_A_DEFECT,
            Outcome::Failed => self.once && defects <= RETRIES_OF_A_DEFECT,
            Outcome::Ran(_) | Outcome::Skipped => false,
        }
    }

    /// The wait before the next scheduled run, or `None` when there is none. `late` is how long
    /// the last run started after it was due: the next one makes up for it.
    fn next_schedule(&self, late: Duration) -> Option<Duration> {
        (!self.once).then(|| self.every.saturating_sub(late))
    }

    /// Doubles at each failure in a row, plus some seconds of the job's own, so the jobs that
    /// failed together don't come back together. Never longer than the job's own interval.
    fn retry_after(&self, failures: u32) -> Duration {
        let doubled = FIRST_RETRY_AFTER
            .saturating_mul(2_u32.saturating_pow(failures.saturating_sub(1)))
            .min(RETRY_AT_MOST_EVERY);
        let own = Duration::from_secs(self.lock_key().unsigned_abs() % RETRY_SPREAD_SECS);
        (doubled + own).min(self.every)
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
        routine_runs::job(),
        salary_launch::daily(chrono::Utc::now()),
        salary_launch::at_startup(),
        employee_terminations::daily(chrono::Utc::now()),
        employee_terminations::at_startup(),
        time_clock_invitations::job(),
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
    let lanes = Arc::new(Lanes::new());
    jobs.into_iter()
        .map(|job| tokio::spawn(schedule(pool.clone(), job, lanes.clone(), shutdown.clone())))
        .collect()
}

async fn schedule(pool: PgPool, job: Job, lanes: Arc<Lanes>, shutdown: CancellationToken) {
    let mut wait = job.first_run_after;
    let mut due = Instant::now() + wait;
    let (mut failures, mut defects) = (0, 0);
    loop {
        let turn = tokio::select! {
            _ = shutdown.cancelled() => break,
            turn = async {
                tokio::time::sleep(wait).await;
                lanes.of(&job).acquire().await
            } => turn,
        };
        let Ok(turn) = turn else { break };
        let late = due.elapsed();
        let outcome = run_once(&pool, &job).await;
        drop(turn);

        if matches!(outcome, Outcome::Failed | Outcome::Incomplete) {
            defects += 1;
        }
        if job.tries_again(outcome, defects) {
            failures += 1;
            wait = job.retry_after(failures);
            tracing::warn!(
                job = job.name,
                failures,
                retry_in_secs = wait.as_secs(),
                "job will be tried again"
            );
            continue;
        }
        if defects > RETRIES_OF_A_DEFECT {
            tracing::error!(
                job = job.name,
                failures = defects,
                "job gave up trying again"
            );
        }
        (failures, defects) = (0, 0);
        let Some(next) = job.next_schedule(late) else {
            break;
        };
        wait = next;
        due = Instant::now() + wait;
    }
    tracing::info!(job = job.name, "job stopped");
}

fn failure(error: &(dyn Error + 'static)) -> Outcome {
    if is_connection_failure(error) {
        Outcome::NoConnection
    } else if run_failures(error).is_some() {
        Outcome::Incomplete
    } else {
        Outcome::Failed
    }
}

fn causes<'a>(error: &'a (dyn Error + 'static)) -> impl Iterator<Item = &'a (dyn Error + 'static)> {
    std::iter::successors(Some(error), |&error| error.source())
}

fn run_failures<'a>(error: &'a (dyn Error + 'static)) -> Option<&'a RunFailures> {
    causes(error).find_map(|error| error.downcast_ref())
}

/// Whether the database gave no connection, or the connection was lost.
fn is_connection_failure(error: &(dyn Error + 'static)) -> bool {
    if let Some(run) = run_failures(error) {
        return run
            .failures()
            .iter()
            .any(|failure| is_connection_failure(failure));
    }
    causes(error).any(|error| match error.downcast_ref::<sqlx::Error>() {
        Some(
            sqlx::Error::PoolTimedOut
            | sqlx::Error::PoolClosed
            | sqlx::Error::WorkerCrashed
            | sqlx::Error::Io(_),
        ) => true,
        Some(sqlx::Error::Database(error)) => error.code().is_some_and(|code| {
            code.starts_with("08") || code.starts_with("57P") || code == "53300"
        }),
        _ => false,
    })
}

pub async fn run_once(pool: &PgPool, job: &Job) -> Outcome {
    let request_id = Uuid::now_v7();
    let span = tracing::info_span!("job", job = job.name, request_id = %request_id);

    async {
        match job.limit {
            RunLimit::CutAfter(limit) => {
                let run = RunPool::new(pool, request_id);
                match tokio::time::timeout(limit, locked_run(run.pool(), job, request_id)).await {
                    Ok(outcome) => {
                        run.close().await;
                        outcome
                    }
                    Err(_) => {
                        run.cut(pool).await;
                        tracing::error!(
                            limit_secs = limit.as_secs(),
                            error = "the run took too long and was cut",
                            "job failed"
                        );
                        Outcome::Incomplete
                    }
                }
            }
            RunLimit::ErrorAfter(limit) => {
                let mut run = std::pin::pin!(locked_run(pool, job, request_id));
                match tokio::time::timeout(limit, &mut run).await {
                    Ok(outcome) => outcome,
                    Err(_) => {
                        tracing::error!(
                            limit_secs = limit.as_secs(),
                            "job is taking too long; it goes on"
                        );
                        run.await
                    }
                }
            }
        }
    }
    .instrument(span)
    .await
}

async fn locked_run(pool: &PgPool, job: &Job, request_id: Uuid) -> Outcome {
    let mut connection = match pool.acquire().await {
        Ok(connection) => connection,
        Err(error) => {
            tracing::error!(error = %error, "job could not get a connection");
            return Outcome::NoConnection;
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
            return failure(&error);
        }
    }

    let outcome =
        match AbortOnDropHandle::new(tokio::spawn((job.run)(pool.clone(), Some(request_id)))).await
        {
            Ok(Ok(count)) => {
                job.finished(count);
                Outcome::Ran(count)
            }
            Ok(Err(error)) => {
                if let Some(run) = run_failures(&error) {
                    let failed = run.failures().len();
                    tracing::error!(failed, error = %run, "job failed");
                } else if job.reports_failure() {
                    tracing::error!(error = %error, cause = %root_cause(&error), "job failed");
                } else {
                    tracing::debug!(error = %error, "job failed");
                }
                failure(&error)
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
            time_clock_limits: Arc::new(crate::adapters::time_clock_limits::TimeClockLimits::new()),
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
                ("routine_runs", 15 * MINUTE),
                ("salary_launch", DAY),
                ("salary_launch_startup", DAY),
                ("employee_terminations", DAY),
                ("employee_terminations_startup", DAY),
                ("time_clock_invitations", DAY),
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

    #[test]
    fn the_jobs_people_wait_for_never_wait_for_a_file_or_a_long_run() {
        let in_lane = |lane: Lane| -> Vec<&str> {
            let hourly = all(&gateways(), HOURLY, false, true);
            hourly
                .iter()
                .filter(|job| job.lane == lane)
                .map(|job| job.name)
                .collect()
        };

        assert_eq!(
            in_lane(Lane::Quick),
            [
                "ticket_stock",
                "ticket_reposts",
                "scale_removals",
                "ticket_alerts",
                "scheduled_company_purges",
                "routine_runs",
                "employee_terminations",
                "employee_terminations_startup",
            ]
        );
        assert_eq!(in_lane(Lane::External), ["upload_sessions"]);
        assert_eq!(awaiting_alerts::job().lane, Lane::Quick);
    }

    #[test]
    fn only_the_quick_runs_are_cut() {
        for job in all(&gateways(), HOURLY, false, true) {
            let cut = matches!(job.limit, RunLimit::CutAfter(limit) if limit == 2 * MINUTE);
            assert_eq!(cut, job.lane == Lane::Quick, "{}", job.name);
        }
    }

    #[test]
    fn a_run_without_a_connection_is_tried_again_before_its_next_schedule() {
        let daily = Job::new("test.daily", MINUTE, DAY, |_, _| Box::pin(async { Ok(0) }));

        let mut waits = Vec::new();
        for failures in 1..=9 {
            assert!(daily.tries_again(Outcome::NoConnection, 0));
            let wait = daily.retry_after(failures);
            waits.push(wait.as_secs() - wait.as_secs() % 30);
        }
        assert_eq!(waits, [30, 60, 120, 240, 480, 960, 1800, 1800, 1800]);

        assert!(!daily.tries_again(Outcome::Failed, 1));
        assert!(!daily.tries_again(Outcome::Ran(1), 0));
        assert_eq!(daily.next_schedule(10 * MINUTE), Some(DAY - 10 * MINUTE));
        let frequent = Job::new("test.frequent", MINUTE, Duration::from_secs(10), |_, _| {
            Box::pin(async { Ok(0) })
        });
        assert_eq!(frequent.retry_after(5), Duration::from_secs(10));
    }

    #[test]
    fn a_lost_connection_is_tried_again_without_limit_and_a_defect_is_not() {
        let new = || Job::new("test.job", MINUTE, DAY, |_, _| Box::pin(async { Ok(0) }));
        let (daily, once) = (new(), new().once());

        for job in [&daily, &once] {
            assert!(job.tries_again(Outcome::NoConnection, 1_000));
            assert!(job.tries_again(Outcome::Incomplete, RETRIES_OF_A_DEFECT));
            assert!(!job.tries_again(Outcome::Incomplete, RETRIES_OF_A_DEFECT + 1));
            for outcome in [Outcome::Ran(0), Outcome::Skipped] {
                assert!(!job.tries_again(outcome, 0));
            }
        }
        assert!(once.tries_again(Outcome::Failed, RETRIES_OF_A_DEFECT));
        assert!(!once.tries_again(Outcome::Failed, RETRIES_OF_A_DEFECT + 1));
        assert_eq!(once.next_schedule(Duration::ZERO), None);
    }

    #[test]
    fn the_jobs_that_failed_together_do_not_come_back_together() {
        let waits: std::collections::HashSet<Duration> = [
            "salary_launch_startup",
            "employee_terminations_startup",
            "scale_auto_reversal_summaries_startup",
            "fiscal_note_snapshots",
        ]
        .into_iter()
        .map(|name| counting_job(name).retry_after(1))
        .collect();

        assert_eq!(waits.len(), 4);
    }

    #[test]
    fn a_lost_connection_is_told_from_the_other_failures() {
        let repository =
            |error: sqlx::Error| UseCaseError::from(shared_kernel::RepositoryError::from(error));

        assert_eq!(
            failure(&repository(sqlx::Error::PoolTimedOut)),
            Outcome::NoConnection
        );
        assert_eq!(
            failure(&repository(sqlx::Error::RowNotFound)),
            Outcome::Failed
        );
        assert_eq!(failure(&UseCaseError::Forbidden("system")), Outcome::Failed);

        let run = |failures| RunFailures::check(failures).unwrap_err();
        let broken = || UseCaseError::NotFound("employee");
        assert_eq!(failure(&run(vec![broken()])), Outcome::Incomplete);
        assert_eq!(
            failure(&run(vec![broken(), repository(sqlx::Error::PoolTimedOut)])),
            Outcome::NoConnection
        );
        assert_eq!(
            run_failures(&run(vec![broken(), broken()]))
                .unwrap()
                .to_string(),
            "2 failed; the first: employee not found"
        );
        assert!(RunFailures::check(Vec::new()).is_ok());
    }

    async fn small_pool(pool: &PgPool) -> PgPool {
        sqlx::postgres::PgPoolOptions::new()
            .max_connections(crate::config::MIN_DATABASE_MAX_CONNECTIONS)
            .acquire_timeout(Duration::from_secs(5))
            .connect_with((*pool.connect_options()).clone())
            .await
            .unwrap()
    }

    fn working_job(name: &'static str, lane: Lane, done: Arc<AtomicUsize>) -> Job {
        let mut job = Job::new(name, Duration::ZERO, DAY, move |pool, _| {
            let done = done.clone();
            Box::pin(async move {
                let mut tx = pool
                    .begin()
                    .await
                    .map_err(shared_kernel::RepositoryError::from)?;
                sqlx::query("SELECT pg_sleep(0.02)")
                    .execute(&mut *tx)
                    .await
                    .map_err(shared_kernel::RepositoryError::from)?;
                sqlx::query("SELECT pg_sleep(0.02)")
                    .execute(&pool)
                    .await
                    .map_err(shared_kernel::RepositoryError::from)?;
                done.fetch_add(1, Ordering::SeqCst);
                Ok(1)
            })
        });
        job.lane = lane;
        job
    }

    /// The defect of 2026-12-26: a minute after each startup every job held the connection of its
    /// lock and waited for another, the dispatcher's two were held as well, and the requests waited
    /// 5 seconds for nothing. Here everything competes for the smallest pool allowed.
    #[sqlx::test]
    async fn every_job_at_once_never_makes_a_request_wait_a_second(pool: PgPool) {
        let pool = small_pool(&pool).await;
        let listeners = [pool.acquire().await.unwrap(), pool.acquire().await.unwrap()];
        let dispatchers = [pool.clone(), pool.clone()].map(|pool| {
            tokio::spawn(async move {
                for _ in 0..40 {
                    let tx = pool.begin().await.unwrap();
                    sqlx::query("SELECT pg_sleep(0.02)")
                        .execute(&pool)
                        .await
                        .unwrap();
                    tx.commit().await.unwrap();
                }
            })
        });
        let stop = CancellationToken::new();
        let requests: Vec<JoinHandle<Duration>> = (0..8)
            .map(|_| {
                let (pool, stop) = (pool.clone(), stop.clone());
                tokio::spawn(async move {
                    let mut slowest = Duration::ZERO;
                    while !stop.is_cancelled() {
                        let started = Instant::now();
                        sqlx::query("SELECT pg_sleep(0.002)")
                            .execute(&pool)
                            .await
                            .unwrap();
                        slowest = slowest.max(started.elapsed());
                    }
                    slowest
                })
            })
            .collect();

        const NAMES: [&str; 24] = [
            "test.w01", "test.w02", "test.w03", "test.w04", "test.w05", "test.w06", "test.w07",
            "test.w08", "test.w09", "test.w10", "test.w11", "test.w12", "test.w13", "test.w14",
            "test.w15", "test.w16", "test.w17", "test.w18", "test.w19", "test.w20", "test.w21",
            "test.w22", "test.w23", "test.w24",
        ];
        let done = Arc::new(AtomicUsize::new(0));
        let shutdown = CancellationToken::new();
        let jobs = NAMES
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let lane = [Lane::Quick, Lane::External, Lane::Long][index % 3];
                let job = working_job(name, lane, done.clone());
                if lane == Lane::Quick {
                    job.quick()
                } else {
                    job
                }
            })
            .collect();
        let handles = start(pool.clone(), jobs, shutdown.clone());

        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while done.load(Ordering::SeqCst) < NAMES.len() && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        stop.cancel();
        let mut slowest = Duration::ZERO;
        for request in requests {
            slowest = slowest.max(request.await.unwrap());
        }
        for dispatcher in dispatchers {
            dispatcher.await.unwrap();
        }
        drop(listeners);
        shutdown.cancel();
        for handle in handles {
            handle.await.unwrap();
        }

        assert_eq!(done.load(Ordering::SeqCst), NAMES.len());
        assert!(slowest < Duration::from_secs(1), "{slowest:?}");
    }

    #[sqlx::test]
    async fn a_job_that_runs_once_gives_up_on_a_defect_that_repeats_itself(pool: PgPool) {
        let runs = Arc::new(AtomicUsize::new(0));
        let job = {
            let runs = runs.clone();
            Job::new(
                "test.once_defect",
                Duration::ZERO,
                Duration::from_millis(10),
                move |_, _| {
                    runs.fetch_add(1, Ordering::SeqCst);
                    Box::pin(async {
                        RunFailures::check(vec![UseCaseError::NotFound("employee")])?;
                        Ok(1)
                    })
                },
            )
            .once()
        };

        for handle in start(pool, vec![job], CancellationToken::new()) {
            tokio::time::timeout(Duration::from_secs(5), handle)
                .await
                .unwrap()
                .unwrap();
        }

        assert_eq!(runs.load(Ordering::SeqCst), 7);
    }

    #[sqlx::test]
    async fn a_job_that_runs_once_goes_on_until_it_succeeds_then_stops(pool: PgPool) {
        let runs = Arc::new(AtomicUsize::new(0));
        let job = {
            let runs = runs.clone();
            Job::new(
                "test.once_until",
                Duration::ZERO,
                Duration::from_millis(10),
                move |_, _| {
                    let run = runs.fetch_add(1, Ordering::SeqCst);
                    Box::pin(async move {
                        match run {
                            0 => Err(shared_kernel::RepositoryError::from(
                                sqlx::Error::PoolTimedOut,
                            )
                            .into()),
                            1 => Err(UseCaseError::Forbidden("system")),
                            _ => Ok(1),
                        }
                    })
                },
            )
            .once()
        };

        for handle in start(pool, vec![job], CancellationToken::new()) {
            tokio::time::timeout(Duration::from_secs(5), handle)
                .await
                .unwrap()
                .unwrap();
        }

        assert_eq!(runs.load(Ordering::SeqCst), 3);
    }

    #[sqlx::test]
    async fn a_long_run_never_holds_the_quick_jobs(pool: PgPool) {
        let released = Arc::new(Semaphore::new(0));
        let long = {
            let released = released.clone();
            Job::new("test.long_run", Duration::ZERO, DAY, move |_, _| {
                let released = released.clone();
                Box::pin(async move {
                    let _turn = released.acquire().await;
                    Ok(1)
                })
            })
        };
        let done = Arc::new(AtomicUsize::new(0));
        let behind = Arc::new(AtomicUsize::new(0));
        let shutdown = CancellationToken::new();
        let mut waiting = working_job("test.behind", Lane::Long, behind.clone());
        waiting.first_run_after = Duration::from_millis(200);
        let mut quick = working_job("test.quick", Lane::Quick, done.clone());
        quick.first_run_after = Duration::from_millis(200);
        quick.every = Duration::from_millis(50);
        let handles = start(pool, vec![long, waiting, quick], shutdown.clone());

        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while done.load(Ordering::SeqCst) < 5 {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the quick job waited"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(behind.load(Ordering::SeqCst), 0);

        released.add_permits(1);
        while behind.load(Ordering::SeqCst) < 1 {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the lane stayed taken"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        shutdown.cancel();
        for handle in handles {
            handle.await.unwrap();
        }
    }

    /// Writes a row in a transaction, then waits for a table another session holds.
    fn stuck_job(limit: Duration) -> Job {
        let mut job = Job::new("test.stuck", Duration::ZERO, DAY, |pool, _| {
            Box::pin(async move {
                let work = async {
                    let mut tx = pool.begin().await?;
                    sqlx::query("INSERT INTO test_written VALUES (1)")
                        .execute(&mut *tx)
                        .await?;
                    sqlx::query("SELECT * FROM test_held")
                        .execute(&mut *tx)
                        .await?;
                    tx.commit().await
                };
                work.await.map_err(shared_kernel::RepositoryError::from)?;
                Ok(1)
            })
        })
        .quick();
        job.limit = RunLimit::CutAfter(limit);
        job
    }

    async fn hold_a_table(pool: &PgPool) -> sqlx::Transaction<'static, sqlx::Postgres> {
        for statement in [
            "CREATE TABLE test_written (n int)",
            "CREATE TABLE test_held (n int)",
        ] {
            sqlx::query(statement).execute(pool).await.unwrap();
        }
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE test_held")
            .execute(&mut *holder)
            .await
            .unwrap();
        holder
    }

    #[sqlx::test]
    async fn a_quick_run_that_takes_too_long_is_undone_and_frees_its_lock(pool: PgPool) {
        let holder = hold_a_table(&pool).await;
        let job = stuck_job(Duration::from_millis(500));

        assert_eq!(run_once(&pool, &job).await, Outcome::Incomplete);

        let left: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND application_name LIKE 'scvc-job-%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(left, 0);
        let mut other_instance = pool.acquire().await.unwrap();
        let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
            .bind(job.lock_key())
            .fetch_one(&mut *other_instance)
            .await
            .unwrap();
        assert!(locked);
        sqlx::query("LOCK TABLE test_written NOWAIT")
            .execute(&mut *pool.begin().await.unwrap())
            .await
            .unwrap();
        holder.commit().await.unwrap();
        let written: i64 = sqlx::query_scalar("SELECT count(*) FROM test_written")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(written, 0);
    }

    #[sqlx::test]
    async fn the_next_quick_job_runs_right_after_one_is_cut(pool: PgPool) {
        let _holder = hold_a_table(&pool).await;
        let done = Arc::new(AtomicUsize::new(0));
        let mut next = working_job("test.next", Lane::Quick, done.clone());
        next.first_run_after = Duration::from_millis(100);
        let shutdown = CancellationToken::new();
        let started = Instant::now();
        let handles = start(
            pool,
            vec![stuck_job(Duration::from_secs(1)), next],
            shutdown.clone(),
        );

        while done.load(Ordering::SeqCst) == 0 {
            assert!(started.elapsed() < Duration::from_secs(5), "it waited");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(started.elapsed() >= Duration::from_secs(1));

        shutdown.cancel();
        for handle in handles {
            handle.await.unwrap();
        }
    }

    #[sqlx::test]
    async fn a_run_of_another_lane_goes_on_after_its_limit(pool: PgPool) {
        let mut job = working_job("test.slow", Lane::Long, Arc::new(AtomicUsize::new(0)));
        job.limit = RunLimit::ErrorAfter(Duration::from_millis(1));

        assert_eq!(run_once(&pool, &job).await, Outcome::Ran(1));
    }

    #[sqlx::test]
    async fn a_run_whose_lock_connection_drops_frees_the_lock(pool: PgPool) {
        let job = Job::new("test.dropped", Duration::ZERO, DAY, |pool, _| {
            Box::pin(async move {
                sqlx::query(
                    "SELECT pg_terminate_backend(pid) FROM pg_locks
                     WHERE locktype = 'advisory' AND granted
                       AND database = (SELECT oid FROM pg_database WHERE datname = current_database())
                       AND pid <> pg_backend_pid()",
                )
                .execute(&pool)
                .await
                .map_err(shared_kernel::RepositoryError::from)?;
                Ok(3)
            })
        });

        assert_eq!(run_once(&pool, &job).await, Outcome::Ran(3));

        let mut other_instance = pool.acquire().await.unwrap();
        let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
            .bind(job.lock_key())
            .fetch_one(&mut *other_instance)
            .await
            .unwrap();
        assert!(locked);
    }

    #[sqlx::test]
    async fn a_run_that_gets_no_connection_says_so(pool: PgPool) {
        let small = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_millis(100))
            .connect_with((*pool.connect_options()).clone())
            .await
            .unwrap();
        let job = working_job("test.starved", Lane::Quick, Arc::new(AtomicUsize::new(0)));

        assert_eq!(run_once(&small, &job).await, Outcome::NoConnection);

        let _held = small.acquire().await.unwrap();
        assert_eq!(run_once(&small, &job).await, Outcome::NoConnection);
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
