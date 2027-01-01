mod adapters;
mod assistant_gate;
mod assistant_operations;
mod config;
mod dispatcher;
#[cfg(test)]
mod env_contract_tests;
mod gateways;
mod jobs;
mod middleware;
mod openapi;
mod outbox_events;
mod router;
mod server;
mod upload_events;

use std::error::Error;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeDelta, Utc};
use clap::{Args, Parser, Subcommand};
use shared_kernel::events::EventSubscriber;
use shared_kernel::typeset::Typesetter;
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

use crate::adapters::{
    FarmingPlantingDirectory, FinanceClosedMonths, FinanceHarvestClosingDirectory,
    FinanceOperationDirectory, FinanceSalaryDirectory, FinanceUndoGuard, FiscalNoteSupplies,
    InventoryHarvestCatalog, InventoryProductCatalog, InventoryStockDirectory,
    PartyCompanyDirectory, PartyMemberDirectory, PartyPartnerDirectory, PartyRecipientDirectory,
    ProcurementPurchaseRequestDirectory, StaffEmployeeLinks, WeighingTicketDirectory,
};
use crate::config::{Config, Messaging};
use crate::dispatcher::Dispatcher;
use crate::gateways::Gateways;

type BoxError = Box<dyn Error + Send + Sync>;

const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);
const LOCK_PATIENCE: Duration = Duration::from_secs(150);
const LOCK_RETRY_WAIT: Duration = Duration::from_secs(1);
const LOCK_NOT_AVAILABLE: &str = "55P03";
const DEADLOCK_DETECTED: &str = "40P01";
const CHECK_COMPILE_CAP: Duration = Duration::from_secs(30);
const CHECK_MARGIN: TimeDelta = TimeDelta::minutes(5);

#[derive(Parser)]
#[command(name = "app", about = "The Management API")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Put failed outbox events back in the queue and exit")]
    RequeueFailed(RequeueArgs),
    #[command(about = "Write the OpenAPI spec to backend/openapi.json and exit")]
    ExportOpenapi,
    #[command(
        about = "Fill finance.installments.company_id from the titles in batches, then print what is left and exit (ADR 0020 D4-2)"
    )]
    BackfillInstallmentCompanies(BackfillArgs),
    #[command(
        about = "List the receivables and commissions from before the split that would be linked to their allocation, and those that would not and why, in a private file, then exit; writes nothing to the database (ADR 0037 R2)"
    )]
    LegacyLinksReport(LegacyLinksReportArgs),
    #[command(
        about = "Link the list named by its code, only if it is still the same, then exit (ADR 0037 R2). Run it only after the user approved that list"
    )]
    LinkLegacyMoney(LinkLegacyMoneyArgs),
    #[command(
        about = "Render every published document version and compare every issued document, reading only; print ids, counts and hashes and exit (ADR 0035 A3.11)"
    )]
    CheckPrintableTemplates(CheckPrintableTemplatesArgs),
}

#[derive(Args)]
struct LegacyLinksReportArgs {
    #[arg(long, help = "A new file, outside any repository")]
    output: PathBuf,
}

#[derive(Args)]
struct LinkLegacyMoneyArgs {
    #[arg(long, help = "The code the report printed for the approved list")]
    list: String,
    #[arg(
        long,
        help = "Do everything under the same lock on the sales, then undo it; in production it needs its own approval"
    )]
    rehearse: bool,
}

#[derive(Args)]
struct CheckPrintableTemplatesArgs {
    #[arg(
        long,
        help = "Only what was published or issued until this moment, such as 2027-01-10T01:00:00Z, at least 5 minutes ago"
    )]
    until: DateTime<Utc>,
    #[arg(long, help = "Don't read the stored files, nor the S3_* settings")]
    skip_files: bool,
}

#[derive(Args)]
struct BackfillArgs {
    #[arg(long, default_value_t = 5_000, value_parser = clap::value_parser!(i64).range(1..=10_000), help = "Rows per batch, one transaction each")]
    batch: i64,
    #[arg(
        long,
        default_value_t = 500,
        help = "Milliseconds to wait between batches"
    )]
    pause_ms: u64,
}

#[derive(Args)]
#[group(required = true, multiple = true)]
struct RequeueArgs {
    #[arg(long, help = "The id of one failed event")]
    id: Option<Uuid>,
    #[arg(
        long = "type",
        help = "The type of the failed events, such as UserPurged"
    )]
    event_type: Option<String>,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    dotenvy::dotenv().ok();
    init_tracing(matches!(
        cli.command,
        Some(Command::CheckPrintableTemplates(_))
    ));

    let result = match cli.command {
        None => serve().await,
        Some(Command::RequeueFailed(args)) => requeue_failed(args).await,
        Some(Command::ExportOpenapi) => export_openapi(),
        Some(Command::BackfillInstallmentCompanies(args)) => {
            backfill_installment_companies(args).await
        }
        Some(Command::LegacyLinksReport(args)) => legacy_links_report(args).await,
        Some(Command::LinkLegacyMoney(args)) => link_legacy_money(args).await,
        Some(Command::CheckPrintableTemplates(args)) => check_printable_templates(args).await,
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = %error, "stopped");
            ExitCode::FAILURE
        }
    }
}

fn init_tracing(to_stderr: bool) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let subscriber = tracing_subscriber::fmt().with_env_filter(filter);
    let _ = if to_stderr {
        subscriber.with_writer(std::io::stderr).try_init()
    } else {
        subscriber.try_init()
    };
}

async fn serve() -> Result<(), BoxError> {
    let config = Config::from_env()?;
    let gateways = Gateways::build(&config)?;
    let pool = connect_migrated(&config).await?;

    let messages = message_gateway(&config.messaging)?;
    let router = router::build(pool.clone(), &config, &gateways, openapi::spec())?;
    let shutdown = CancellationToken::new();
    let dispatchers =
        Dispatcher::codes_and_others(&pool, subscribers(&pool, &config, messages, &gateways))
            .map(|dispatcher| tokio::spawn(dispatcher.run(shutdown.clone())));
    let mut all_jobs = jobs::all(
        &gateways,
        config.awaiting_alert_mode,
        config.fiscal_retention_purge_enabled,
        config.cameras_enabled,
    );
    all_jobs.extend(jobs::camera_stream_watch(&pool, &config, &gateways));
    let internal = match (config.cameras(), &gateways.media_server) {
        (Some(media), Some(_)) => {
            let router = router::build_internal(pool.clone(), media)?;
            let listener = TcpListener::bind(media.internal_bind_address).await?;
            tracing::info!(address = %media.internal_bind_address, "media authorization listening");
            Some((listener, router))
        }
        _ if !config.cameras_enabled => {
            tracing::info!("FEATURE_CAMERAS is off: the cameras are off");
            None
        }
        _ => {
            tracing::info!("MEDIA_* are not set: the cameras are off");
            None
        }
    };
    let jobs = jobs::start(pool.clone(), all_jobs, shutdown.clone());

    let listener = TcpListener::bind(config.bind_address).await?;
    tracing::info!(address = %config.bind_address, "listening");
    let stop = CancellationToken::new();
    let signal = {
        let stop = stop.clone();
        async move {
            shutdown_signal().await;
            stop.cancel();
        }
    };
    let public = server::serve(
        listener,
        router,
        server::HEADER_READ_TIMEOUT,
        server::SHUTDOWN_DEADLINE,
        stop.clone().cancelled_owned(),
    );
    let internal = async {
        if let Some((listener, router)) = internal {
            server::serve(
                listener,
                router,
                server::HEADER_READ_TIMEOUT,
                server::SHUTDOWN_DEADLINE,
                stop.clone().cancelled_owned(),
            )
            .await;
        }
    };
    tokio::join!(signal, public, internal);

    tracing::info!("requests finished: stopping the dispatchers and the jobs");
    shutdown.cancel();
    for dispatcher in dispatchers {
        dispatcher.await?;
    }
    for job in jobs {
        job.await?;
    }
    pool.close().await;
    tracing::info!("stopped gracefully");
    Ok(())
}

async fn connect(database_url: &str, max_connections: u32) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect(database_url)
        .await
}

/// A migration that finds its table locked by an open session gives up after its `lock_timeout`,
/// or at once when Postgres ends a deadlock with it.
/// Exiting then would make Compose give up on the Deploy, so the migrations are tried again here.
/// Each try has its own pool: a failed one leaves the migrator's advisory lock on its connection.
async fn connect_migrated(config: &Config) -> Result<PgPool, BoxError> {
    let started = Instant::now();
    loop {
        let pool = connect(&config.database_url, config.database_max_connections).await?;
        match migrate(&pool).await {
            Err(error) if is_lock_conflict(&*error) && started.elapsed() < LOCK_PATIENCE => {
                tracing::warn!(error = %error, "a session holds a table the migrations need: trying again");
                pool.close().await;
                tokio::time::sleep(LOCK_RETRY_WAIT).await;
            }
            result => return result.map(|()| pool),
        }
    }
}

fn is_lock_conflict(error: &(dyn Error + 'static)) -> bool {
    std::iter::successors(Some(error), |&error| error.source()).any(|error| {
        error
            .downcast_ref::<sqlx::Error>()
            .and_then(sqlx::Error::as_database_error)
            .and_then(|error| error.code())
            .is_some_and(|code| code == LOCK_NOT_AVAILABLE || code == DEADLOCK_DETECTED)
    })
}

async fn migrate(pool: &PgPool) -> Result<(), BoxError> {
    sqlx::migrate!().run(pool).await?;
    party::migrate(pool).await?;
    auth::migrate(pool).await?;
    notification::migrate(pool).await?;
    audit::migrate(pool).await?;
    inventory::migrate(pool).await?;
    weighing::migrate(pool).await?;
    finance::migrate(pool).await?;
    fiscal::migrate(pool).await?;
    tasks::migrate(pool).await?;
    staff::migrate(pool).await?;
    procurement::migrate(pool).await?;
    drying::migrate(pool).await?;
    farming::migrate(pool).await?;
    payroll::migrate(pool).await?;
    data_export::migrate(pool).await?;
    monitoring::migrate(pool).await?;
    printable_forms::migrate(pool).await?;
    dashboard::migrate(pool).await?;
    Ok(())
}

fn subscribers(
    pool: &PgPool,
    config: &Config,
    messages: Arc<dyn notification::MessageGateway>,
    gateways: &Gateways,
) -> Vec<Arc<dyn EventSubscriber>> {
    let mut subscribers = upload_events::subscribers(pool.clone(), gateways.file_storage.clone());
    subscribers.push(Arc::new(
        adapters::time_clock_limits::MemberRemovedSubscriber::new(
            gateways.time_clock_limits.clone(),
        ),
    ));
    subscribers.extend(party::subscribers(
        pool.clone(),
        Arc::new(StaffEmployeeLinks::new(pool.clone())),
        gateways.file_storage.clone(),
    ));
    subscribers.extend(auth::subscribers(pool.clone(), config.auth.clone()));
    subscribers.extend(notification::subscribers(
        pool.clone(),
        Arc::new(PartyRecipientDirectory::new(pool.clone())),
        messages,
        config.notification.clone(),
    ));
    subscribers.extend(audit::subscribers(pool.clone()));
    subscribers.extend(inventory::subscribers(
        pool.clone(),
        Arc::new(PartyPartnerDirectory::new(pool.clone())),
        Arc::new(PartyCompanyDirectory::new(pool.clone())),
        Arc::new(FinanceUndoGuard::new(pool.clone())),
        Arc::new(FinanceClosedMonths::apart(pool)),
        Arc::new(FinanceHarvestClosingDirectory::new(pool.clone())),
    ));
    subscribers.extend(weighing::subscribers(
        pool.clone(),
        Arc::new(FinanceClosedMonths::new(pool.clone())),
        Arc::new(FiscalNoteSupplies::new(pool)),
    ));
    subscribers.extend(finance::subscribers(
        pool.clone(),
        Arc::new(PartyPartnerDirectory::new(pool.clone())),
        Arc::new(InventoryProductCatalog::new(pool.clone())),
        Arc::new(InventoryHarvestCatalog::new(pool.clone())),
        Arc::new(WeighingTicketDirectory::new(pool.clone())),
        Arc::new(InventoryStockDirectory::new(pool.clone())),
        Arc::new(PartyMemberDirectory::new(pool.clone())),
        Arc::new(FarmingPlantingDirectory::new(pool.clone())),
        Arc::new(ProcurementPurchaseRequestDirectory::new(pool.clone())),
        gateways.file_storage.clone(),
    ));
    subscribers.push(finance::fiscal_note_subscriber(pool.clone()));
    subscribers.push(finance::withholding_competence_subscriber(pool.clone()));
    subscribers.extend(fiscal::subscribers(
        pool.clone(),
        gateways.file_storage.clone(),
        Arc::new(FinanceOperationDirectory::new(pool.clone())),
    ));
    subscribers.extend(tasks::subscribers(
        pool.clone(),
        gateways.file_storage.clone(),
    ));
    subscribers.extend(staff::subscribers(
        pool.clone(),
        Arc::new(FinanceSalaryDirectory::new(pool.clone())),
        Arc::new(PartyCompanyDirectory::new(pool.clone())),
    ));
    subscribers.extend(procurement::subscribers(
        pool.clone(),
        gateways.file_storage.clone(),
    ));
    subscribers.extend(drying::subscribers(pool.clone()));
    subscribers.extend(farming::subscribers(pool.clone()));
    subscribers.extend(payroll::subscribers(
        pool.clone(),
        gateways.file_storage.clone(),
    ));
    subscribers.extend(data_export::subscribers(
        pool.clone(),
        gateways.file_storage.clone(),
    ));
    subscribers.extend(monitoring::subscribers(
        pool.clone(),
        gateways.media_server.clone(),
    ));
    subscribers.extend(printable_forms::subscribers(
        pool.clone(),
        adapters::printable_forms_pdfs(gateways.file_storage.clone()),
    ));
    subscribers.extend(dashboard::subscribers(pool.clone()));
    let last = outbox_events::CompanyPurgedSubscriber::new(pool.clone(), &subscribers);
    subscribers.push(Arc::new(last));
    subscribers
}

fn message_gateway(
    messaging: &Messaging,
) -> Result<Arc<dyn notification::MessageGateway>, BoxError> {
    let (email, whatsapp): (
        Arc<dyn notification::MessageGateway>,
        Arc<dyn notification::MessageGateway>,
    ) = match messaging {
        Messaging::Log => (
            Arc::new(notification::LogGateway),
            Arc::new(notification::LogGateway),
        ),
        Messaging::Providers { smtp, evolution } => (
            Arc::new(
                notification::SmtpGateway::new(smtp.clone())
                    .map_err(|error| gateway_setup("SMTP_*", &error))?,
            ),
            Arc::new(
                notification::EvolutionGateway::new(evolution.clone())
                    .map_err(|error| gateway_setup("EVOLUTION_*", &error))?,
            ),
        ),
    };
    Ok(Arc::new(notification::ChannelRouter::new(email, whatsapp)))
}

fn gateway_setup(variables: &str, error: &shared_kernel::UseCaseError) -> BoxError {
    let cause = std::error::Error::source(error)
        .map(|source| format!(" ({source})"))
        .unwrap_or_default();
    format!("invalid {variables} settings: {error}{cause}").into()
}

async fn shutdown_signal() {
    let interrupt = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %error, "could not listen to ctrl-c");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(error = %error, "could not listen to SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = interrupt => {}
        _ = terminate => {}
    }

    tracing::info!("shutting down: finishing the requests in progress");
}

async fn requeue_failed(args: RequeueArgs) -> Result<(), BoxError> {
    let pool = connect(
        &config::database_url_from_env()?,
        config::DEFAULT_DATABASE_MAX_CONNECTIONS,
    )
    .await?;

    let requeued = dispatcher::requeue_failed(&pool, args.id, args.event_type.as_deref()).await?;
    pool.close().await;

    println!("{requeued} failed event(s) put back in the queue");
    Ok(())
}

async fn backfill_installment_companies(args: BackfillArgs) -> Result<(), BoxError> {
    let pool = connect(
        &config::database_url_from_env()?,
        config::DEFAULT_DATABASE_MAX_CONNECTIONS,
    )
    .await?;

    let report = finance::backfill_installment_companies(
        &pool,
        args.batch,
        std::time::Duration::from_millis(args.pause_ms),
    )
    .await;
    pool.close().await;
    let report = report?;

    println!(
        "{} installment(s) filled in {} batch(es); {} left without company_id",
        report.updated, report.batches, report.left_without_company
    );
    if report.left_without_company != 0 {
        return Err("installments without company_id are left: the contract step must wait".into());
    }
    Ok(())
}

async fn legacy_links_report(args: LegacyLinksReportArgs) -> Result<(), BoxError> {
    refuse_in_repository(&args.output)?;
    let pool = connect(
        &config::database_url_from_env()?,
        config::DEFAULT_DATABASE_MAX_CONNECTIONS,
    )
    .await?;

    let report = finance::legacy_link_report(&pool).await;
    pool.close().await;
    let report = report?;

    write_private(&args.output, &report.csv()?)?;
    println!("the list was written; its code is {}", report.code());
    println!("read in {} ms", report.read_in().as_millis());
    for (outcome, rows) in report.counts() {
        println!("{rows}\t{outcome}");
    }
    Ok(())
}

async fn link_legacy_money(args: LinkLegacyMoneyArgs) -> Result<(), BoxError> {
    let pool = connect(
        &config::database_url_from_env()?,
        config::DEFAULT_DATABASE_MAX_CONNECTIONS,
    )
    .await?;

    let run = finance::link_legacy_money(&pool, &args.list, args.rehearse).await;
    pool.close().await;
    let run = run?;

    println!(
        "the sales were locked for {} ms",
        run.locked_for.as_millis()
    );
    match run.outcome {
        finance::LegacyLinking::Linked(links) if args.rehearse => {
            println!("rehearsal: {links} link(s) written and undone");
        }
        finance::LegacyLinking::Linked(links) => println!("{links} link(s) written"),
        finance::LegacyLinking::NothingToLink => println!("nothing to link"),
        finance::LegacyLinking::Refused(rows) => {
            return Err(format!(
                "nothing was linked: {rows} row(s) contradict each other, see the report"
            )
            .into());
        }
        finance::LegacyLinking::ListChanged => {
            return Err(
                "nothing was linked: the list is not the approved one, run the report again".into(),
            );
        }
    }
    Ok(())
}

fn refuse_in_repository(path: &Path) -> Result<(), BoxError> {
    let folder = match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    if folder
        .canonicalize()?
        .ancestors()
        .any(|folder| folder.join(".git").exists())
    {
        return Err("the report has business data: write it outside the repository".into());
    }
    Ok(())
}

/// A new file only its owner reads; an existing one is never written over.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(bytes)
}

async fn connect_read_only(options: PgConnectOptions) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect_with(
            options
                .application_name("check-printable-templates")
                .options([
                    ("default_transaction_read_only", "on"),
                    ("statement_timeout", "30s"),
                    ("lock_timeout", "2s"),
                    ("idle_in_transaction_session_timeout", "30s"),
                ]),
        )
        .await
}

fn connection_failure(error: sqlx::Error) -> BoxError {
    match error {
        sqlx::Error::Database(refusal) => format!(
            "the database refused the connection: {}",
            refusal.code().unwrap_or_default()
        )
        .into(),
        sqlx::Error::Configuration(_) => "DATABASE_URL is not valid".into(),
        _ => "no connection to the database".into(),
    }
}

async fn check_printable_templates(args: CheckPrintableTemplatesArgs) -> Result<(), BoxError> {
    if args.until > Utc::now() - CHECK_MARGIN {
        return Err("--until must be at least 5 minutes ago".into());
    }
    let pdfs = if args.skip_files {
        None
    } else {
        Some(adapters::printable_forms_pdfs(gateways::file_storage(
            &config::file_storage_from_env()?,
        )?))
    };
    let typesetter = Typesetter::new(1)?.with_compile_cap(CHECK_COMPILE_CAP);
    let options = config::database_url_from_env()?
        .parse()
        .map_err(connection_failure)?;
    let pool = connect_read_only(options)
        .await
        .map_err(connection_failure)?;
    let ok = printable_forms::check_published_templates(
        pool.clone(),
        typesetter,
        pdfs,
        args.until,
        &mut |line| println!("{line}"),
    )
    .await;
    pool.close().await;
    if !ok? {
        return Err("the check found an error or a difference".into());
    }
    Ok(())
}

fn export_openapi() -> Result<(), BoxError> {
    let path = openapi::export_path();
    std::fs::write(&path, openapi::spec_json()?)?;
    println!("OpenAPI spec written to {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;
    use shared_kernel::events::Event;

    use super::*;

    fn parse(arguments: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("app").chain(arguments.iter().copied()))
    }

    #[sqlx::test(migrations = false)]
    async fn only_a_lock_conflict_makes_the_migrations_wait(pool: PgPool) {
        sqlx::raw_sql("CREATE TABLE held (id INT)")
            .execute(&pool)
            .await
            .unwrap();
        let mut holder = pool.begin().await.unwrap();
        sqlx::raw_sql("LOCK TABLE held IN ACCESS SHARE MODE")
            .execute(&mut *holder)
            .await
            .unwrap();
        let migration =
            |error| sqlx::Error::from(sqlx::migrate::MigrateError::ExecuteMigration(error, 1));

        let locked =
            sqlx::raw_sql("SET lock_timeout = '50ms'; ALTER TABLE held ADD COLUMN other INT")
                .execute(&pool)
                .await
                .unwrap_err();
        assert!(is_lock_conflict(&migration(locked)));

        let deadlock = sqlx::raw_sql("DO $$ BEGIN RAISE deadlock_detected; END $$")
            .execute(&pool)
            .await
            .unwrap_err();
        assert!(is_lock_conflict(&migration(deadlock)));

        let broken = sqlx::raw_sql("SELECT * FROM missing")
            .execute(&pool)
            .await
            .unwrap_err();
        assert!(!is_lock_conflict(&migration(broken)));
    }

    #[test]
    fn the_cli_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn no_command_serves() {
        assert!(parse(&[]).unwrap().command.is_none());
    }

    #[test]
    fn requeue_failed_takes_an_id() {
        let id = Uuid::now_v7();

        match parse(&["requeue-failed", "--id", &id.to_string()])
            .unwrap()
            .command
        {
            Some(Command::RequeueFailed(args)) => {
                assert_eq!(args.id, Some(id));
                assert_eq!(args.event_type, None);
            }
            _ => panic!("expected requeue-failed"),
        }
    }

    #[test]
    fn requeue_failed_takes_a_type() {
        match parse(&["requeue-failed", "--type", "UserPurged"])
            .unwrap()
            .command
        {
            Some(Command::RequeueFailed(args)) => {
                assert_eq!(args.event_type.as_deref(), Some("UserPurged"));
            }
            _ => panic!("expected requeue-failed"),
        }
    }

    #[test]
    fn requeue_failed_takes_an_id_and_a_type_together() {
        let id = Uuid::now_v7();

        match parse(&[
            "requeue-failed",
            "--id",
            &id.to_string(),
            "--type",
            "UserPurged",
        ])
        .unwrap()
        .command
        {
            Some(Command::RequeueFailed(args)) => {
                assert_eq!(args.id, Some(id));
                assert_eq!(args.event_type.as_deref(), Some("UserPurged"));
            }
            _ => panic!("expected requeue-failed"),
        }
    }

    #[test]
    fn an_unknown_command_is_rejected() {
        assert!(parse(&["migrate"]).is_err());
    }

    #[test]
    fn requeue_failed_needs_an_id_or_a_type() {
        assert!(parse(&["requeue-failed"]).is_err());
    }

    #[test]
    fn requeue_failed_rejects_an_id_that_is_not_a_uuid() {
        assert!(parse(&["requeue-failed", "--id", "42"]).is_err());
    }

    fn registered(overrides: &[(&str, &str)]) -> Vec<(&'static str, &'static str)> {
        let mut variables: std::collections::HashMap<&str, &str> = [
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
        ]
        .into_iter()
        .collect();
        variables.extend(overrides.iter().copied());
        let config =
            Config::from_lookup(|name| variables.get(name).map(|value| value.to_string())).unwrap();
        let gateways = Gateways {
            file_storage: Arc::new(crate::gateways::ScratchStorage::new("main")),
            fiscal: None,
            client_metadata: Arc::new(auth::HttpClientMetadataGateway::new().unwrap()),
            scale_program: Arc::new(crate::gateways::UnconfiguredScaleProgramHost),
            media_server: None,
            typesetter: shared_kernel::typeset::Typesetter::new(
                shared_kernel::typeset::DEFAULT_CONCURRENCY,
            )
            .unwrap(),
            time_clock_limits: Arc::new(crate::adapters::time_clock_limits::TimeClockLimits::new()),
        };
        let pool = PgPool::connect_lazy(&config.database_url).unwrap();

        subscribers(
            &pool,
            &config,
            Arc::new(notification::LogGateway),
            &gateways,
        )
        .iter()
        .map(|subscriber| (subscriber.name(), subscriber.event_type()))
        .collect()
    }

    fn awaiting_link_consumers(overrides: &[(&str, &str)]) -> Vec<&'static str> {
        registered(overrides)
            .into_iter()
            .map(|(_, event_type)| event_type)
            .filter(|event_type| {
                [
                    shared_kernel::events::TicketAwaitingLinkDetected::TYPE,
                    shared_kernel::events::TicketsAwaitingLinkSummarized::TYPE,
                ]
                .contains(event_type)
            })
            .collect()
    }

    #[tokio::test]
    async fn the_end_of_a_membership_reaches_the_time_clock_limits() {
        assert!(registered(&[]).contains(&("time_clock_limits.MemberRemoved", "MemberRemoved")));
    }

    #[tokio::test]
    async fn the_subscriber_that_clears_the_queue_comes_after_every_other() {
        assert_eq!(
            registered(&[]).last(),
            Some(&("outbox.CompanyPurged", "CompanyPurged"))
        );
    }

    #[tokio::test]
    async fn the_salary_events_have_their_subscribers_on_both_sides() {
        let types: std::collections::BTreeSet<&str> = {
            let config = Config::from_lookup(|name| {
                [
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
                ]
                .into_iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
            })
            .unwrap();
            let gateways = Gateways {
                file_storage: Arc::new(crate::gateways::ScratchStorage::new("main")),
                fiscal: None,
                client_metadata: Arc::new(auth::HttpClientMetadataGateway::new().unwrap()),
                scale_program: Arc::new(crate::gateways::UnconfiguredScaleProgramHost),
                media_server: None,
                typesetter: shared_kernel::typeset::Typesetter::new(
                    shared_kernel::typeset::DEFAULT_CONCURRENCY,
                )
                .unwrap(),
                time_clock_limits: Arc::new(
                    crate::adapters::time_clock_limits::TimeClockLimits::new(),
                ),
            };
            let pool = PgPool::connect_lazy(&config.database_url).unwrap();
            subscribers(
                &pool,
                &config,
                Arc::new(notification::LogGateway),
                &gateways,
            )
            .iter()
            .map(|subscriber| subscriber.event_type())
            .collect()
        };

        for event_type in [
            "EmployeeSalaryLaunchRequested",
            "EmployeeSalaryLaunchWithdrawn",
            "ScheduledSalaryRegistered",
            "ScheduledSalaryRejected",
            "ScheduledSalaryCanceled",
            "ScheduledSalaryCancelRefused",
            "ScheduledSalarySettled",
        ] {
            assert!(types.contains(event_type), "{event_type}");
        }
    }

    #[tokio::test]
    async fn the_immediate_mode_always_consumes_both_awaiting_link_events() {
        assert_eq!(
            awaiting_link_consumers(&[
                ("AWAITING_ALERT_MODE", "immediate"),
                ("APP_URL", "http://localhost:3000"),
            ]),
            [
                "TicketAwaitingLinkDetected",
                "TicketsAwaitingLinkSummarized"
            ]
        );
    }

    #[tokio::test]
    async fn the_hourly_mode_without_an_app_url_consumes_no_awaiting_link_event() {
        assert!(awaiting_link_consumers(&[]).is_empty());
        assert_eq!(
            awaiting_link_consumers(&[("APP_URL", "http://localhost:3000")]).len(),
            2
        );
    }

    fn providers(from: &str, api_url: &str) -> Messaging {
        Messaging::Providers {
            smtp: notification::SmtpSettings {
                host: "smtp.example.com".to_string(),
                port: 587,
                username: "sender".to_string(),
                password: "smtp-password".to_string(),
                from: from.to_string(),
            },
            evolution: notification::EvolutionSettings {
                api_url: api_url.to_string(),
                instance: "safra".to_string(),
                instance_token: "instance-token".to_string(),
            },
        }
    }

    #[test]
    fn development_messages_go_to_the_log() {
        assert!(message_gateway(&Messaging::Log).is_ok());
    }

    #[test]
    fn production_messages_go_through_the_providers() {
        assert!(
            message_gateway(&providers(
                "Safra <nao-responda@example.com>",
                "https://evolution.example.com"
            ))
            .is_ok()
        );
    }

    #[test]
    fn an_invalid_sender_stops_the_startup_without_showing_the_password() {
        let error = message_gateway(&providers("nobody", "https://evolution.example.com"))
            .err()
            .unwrap()
            .to_string();

        assert!(error.contains("SMTP_*"));
        assert!(error.contains("smtp_from"));
        assert!(!error.contains("smtp-password"));
    }

    #[test]
    fn an_invalid_evolution_url_stops_the_startup_without_showing_the_token() {
        let error = message_gateway(&providers(
            "Safra <nao-responda@example.com>",
            "evolution.example.com",
        ))
        .err()
        .unwrap()
        .to_string();

        assert!(error.contains("EVOLUTION_*"));
        assert!(error.contains("evolution_api_url"));
        assert!(!error.contains("instance-token"));
    }

    #[test]
    fn backfill_installment_companies_is_a_command_with_bounded_batches() {
        match parse(&["backfill-installment-companies"]).unwrap().command {
            Some(Command::BackfillInstallmentCompanies(args)) => {
                assert_eq!((args.batch, args.pause_ms), (5_000, 500));
            }
            _ => panic!("expected backfill-installment-companies"),
        }
        match parse(&[
            "backfill-installment-companies",
            "--batch",
            "10000",
            "--pause-ms",
            "0",
        ])
        .unwrap()
        .command
        {
            Some(Command::BackfillInstallmentCompanies(args)) => {
                assert_eq!((args.batch, args.pause_ms), (10_000, 0));
            }
            _ => panic!("expected backfill-installment-companies"),
        }
        assert!(parse(&["backfill-installment-companies", "--batch", "10001"]).is_err());
        assert!(parse(&["backfill-installment-companies", "--batch", "0"]).is_err());
    }

    #[test]
    fn the_legacy_links_need_an_output_file_and_a_named_list() {
        match parse(&["legacy-links-report", "--output", "/tmp/lista.csv"])
            .unwrap()
            .command
        {
            Some(Command::LegacyLinksReport(args)) => {
                assert_eq!(args.output, Path::new("/tmp/lista.csv"));
            }
            _ => panic!("expected legacy-links-report"),
        }
        match parse(&["link-legacy-money", "--list", "abc"])
            .unwrap()
            .command
        {
            Some(Command::LinkLegacyMoney(args)) => {
                assert_eq!((args.list.as_str(), args.rehearse), ("abc", false));
            }
            _ => panic!("expected link-legacy-money"),
        }
        assert!(parse(&["legacy-links-report"]).is_err());
        assert!(parse(&["link-legacy-money"]).is_err());
    }

    #[test]
    fn the_report_is_a_new_private_file_outside_a_repository() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!("legacy-links-{}", Uuid::now_v7()));
        let repository = root.join("repository");
        std::fs::create_dir_all(repository.join(".git")).unwrap();
        std::fs::create_dir_all(repository.join("docs")).unwrap();
        let file = root.join("lista.csv");

        assert!(refuse_in_repository(&repository.join("docs/lista.csv")).is_err());
        refuse_in_repository(&file).unwrap();
        write_private(&file, b"linha").unwrap();
        assert!(write_private(&file, b"outra").is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"linha");
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn check_printable_templates_needs_a_moment() {
        assert!(parse(&["check-printable-templates"]).is_err());
        assert!(parse(&["check-printable-templates", "--until", "ontem"]).is_err());
        match parse(&[
            "check-printable-templates",
            "--until",
            "2027-01-10T01:00:00Z",
            "--skip-files",
        ])
        .unwrap()
        .command
        {
            Some(Command::CheckPrintableTemplates(args)) => {
                assert_eq!(args.until.to_rfc3339(), "2027-01-10T01:00:00+00:00");
                assert!(args.skip_files);
            }
            _ => panic!("expected check-printable-templates"),
        }
    }

    #[tokio::test]
    async fn check_printable_templates_refuses_a_moment_that_may_have_an_issue_under_way() {
        let error = check_printable_templates(CheckPrintableTemplatesArgs {
            until: Utc::now() - TimeDelta::minutes(4),
            skip_files: true,
        })
        .await
        .unwrap_err();

        assert!(error.to_string().contains("5 minutes"));
    }

    #[sqlx::test(migrations = false)]
    async fn a_refused_connection_of_the_check_never_shows_the_user_or_the_address(pool: PgPool) {
        let options = pool.connect_options().as_ref().clone();
        let refused = connect_read_only(options.username("invented_user").password("invented"))
            .await
            .unwrap_err();
        assert!(refused.to_string().contains("invented_user"));
        assert_eq!(
            connection_failure(refused).to_string(),
            "the database refused the connection: 28P01"
        );
        for url in ["postgres://invented_user@host:port/x", "invented_user"] {
            let invalid = url.parse::<PgConnectOptions>().unwrap_err();
            assert_eq!(
                connection_failure(invalid).to_string(),
                "DATABASE_URL is not valid"
            );
        }
        assert_eq!(
            connection_failure(sqlx::Error::PoolTimedOut).to_string(),
            "no connection to the database"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_session_of_the_check_refuses_every_write(pool: PgPool) {
        sqlx::query("CREATE TABLE written (id INT)")
            .execute(&pool)
            .await
            .unwrap();
        let options = pool.connect_options().as_ref().clone();
        let read_only = connect_read_only(options).await.unwrap();

        for write in [
            "INSERT INTO written VALUES (1)",
            "DELETE FROM written",
            "CREATE TABLE another (id INT)",
        ] {
            let error = sqlx::query(write).execute(&read_only).await.unwrap_err();
            assert_eq!(
                error.as_database_error().and_then(|error| error.code()),
                Some("25006".into()),
                "{write}"
            );
        }
        assert_eq!(read_only.options().get_max_connections(), 1);
    }

    #[test]
    fn export_openapi_is_a_command() {
        assert!(matches!(
            parse(&["export-openapi"]).unwrap().command,
            Some(Command::ExportOpenapi)
        ));
    }
}
