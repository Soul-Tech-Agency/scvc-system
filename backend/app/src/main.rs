mod adapters;
mod config;
mod dispatcher;
mod jobs;
mod middleware;
mod openapi;
mod router;

use std::error::Error;
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::{Args, Parser, Subcommand};
use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

use crate::config::Config;
use crate::dispatcher::Dispatcher;

type BoxError = Box<dyn Error + Send + Sync>;

const MAX_CONNECTIONS: u32 = 10;
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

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
    init_tracing();

    let result = match cli.command {
        None => serve().await,
        Some(Command::RequeueFailed(args)) => requeue_failed(args).await,
        Some(Command::ExportOpenapi) => export_openapi(),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = %error, "stopped");
            ExitCode::FAILURE
        }
    }
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

async fn serve() -> Result<(), BoxError> {
    let config = Config::from_env()?;
    let pool = connect(&config.database_url).await?;
    migrate(&pool).await?;

    let router = router::build(pool.clone(), &config, openapi::spec());
    let shutdown = CancellationToken::new();
    let dispatcher = tokio::spawn(
        Dispatcher::new(pool.clone(), subscribers(&pool, &config.auth)).run(shutdown.clone()),
    );
    let jobs = jobs::start(pool.clone(), jobs::all(), shutdown.clone());

    let listener = TcpListener::bind(config.bind_address).await?;
    tracing::info!(address = %config.bind_address, "listening");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;

    tracing::info!("requests finished: stopping the dispatcher and the jobs");
    shutdown.cancel();
    dispatcher.await?;
    for job in jobs {
        job.await?;
    }
    pool.close().await;
    tracing::info!("stopped gracefully");
    Ok(())
}

async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect(database_url)
        .await
}

async fn migrate(pool: &PgPool) -> Result<(), BoxError> {
    sqlx::migrate!().run(pool).await?;
    party::migrate(pool).await?;
    auth::migrate(pool).await?;
    Ok(())
}

fn subscribers(pool: &PgPool, auth: &auth::Settings) -> Vec<Arc<dyn EventSubscriber>> {
    let mut subscribers = party::subscribers(pool.clone());
    subscribers.extend(auth::subscribers(pool.clone(), auth.clone()));
    subscribers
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
    let pool = connect(&config::database_url_from_env()?).await?;

    let requeued = dispatcher::requeue_failed(&pool, args.id, args.event_type.as_deref()).await?;
    pool.close().await;

    println!("{requeued} failed event(s) put back in the queue");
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

    use super::*;

    fn parse(arguments: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("app").chain(arguments.iter().copied()))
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

    #[test]
    fn export_openapi_is_a_command() {
        assert!(matches!(
            parse(&["export-openapi"]).unwrap().command,
            Some(Command::ExportOpenapi)
        ));
    }
}
