mod adapters;
mod config;
mod dispatcher;
mod jobs;
mod middleware;
mod openapi;

use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use tokio::sync::watch;
use utoipa::OpenApi;
use uuid::Uuid;

use crate::adapters::PartyUserDirectory;
use crate::config::{AppEnv, Config, ConfigError};
use crate::dispatcher::Dispatcher;
use crate::jobs::{AuthCleanupJob, Job, UnconfirmedUsersJob};
use crate::middleware::{
    AuthAuthenticator, Middleware, PartyCompanyAccess, PgAuditSink, restrict_to_kinds,
};

static MIGRATOR: Migrator = sqlx::migrate!();

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("export-openapi") => export_openapi(),
        Some("requeue-failed") => requeue_failed(&args[1..]).await,
        Some(other) => {
            eprintln!("unknown command: {other}");
            ExitCode::FAILURE
        }
        None => serve().await,
    }
}

fn module_docs() -> Vec<utoipa::openapi::OpenApi> {
    vec![party::ApiDoc::openapi(), auth::ApiDoc::openapi()]
}

fn permission_catalog() -> Arc<[&'static str]> {
    party::PERMISSIONS
        .iter()
        .chain(auth::PERMISSIONS)
        .copied()
        .collect()
}

async fn serve() -> ExitCode {
    let _ = dotenvy::dotenv();
    let configured = Config::from_env(|name| std::env::var(name).ok())
        .and_then(|config| auth_config(&config).map(|auth_config| (config, auth_config)));
    let (config, auth_config) = match configured {
        Ok(configured) => configured,
        Err(error) => {
            eprintln!("configuration error: {error}");
            return ExitCode::FAILURE;
        }
    };
    match run(config, auth_config).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = %error, "the server stopped with an error");
            ExitCode::FAILURE
        }
    }
}

async fn run(
    config: Config,
    auth_config: auth::AuthConfig,
) -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPool::connect(&config.database_url).await?;
    MIGRATOR.run(&pool).await?;
    party::migrate(&pool).await?;
    auth::migrate(&pool).await?;

    let catalog = permission_catalog();
    let users: Arc<dyn auth::UserDirectory> = Arc::new(PartyUserDirectory::new(pool.clone()));

    let modules = Router::new()
        .merge(restrict_to_kinds(
            party::router(pool.clone(), catalog.clone()),
            party::COMPANY_KINDS,
        ))
        .merge(restrict_to_kinds(
            auth::router(pool.clone(), users, catalog, auth_config.clone()),
            auth::COMPANY_KINDS,
        ))
        .method_not_allowed_fallback(|| async { middleware::method_not_allowed() })
        .fallback(|| async { middleware::not_found() });
    let api = Middleware::new(
        &config,
        Arc::new(PgAuditSink::new(pool.clone())),
        Arc::new(AuthAuthenticator::new(pool.clone())),
        Arc::new(PartyCompanyAccess::new(pool.clone())),
        auth::expired_session_cookie(),
    )
    .apply(modules);

    let mut app = Router::new()
        .route("/health", get(health))
        .with_state(pool.clone())
        .merge(api);
    if config.app_env == AppEnv::Development {
        app = app.merge(openapi::docs_router(openapi::spec(module_docs())));
    }

    let mut subscribers = party::subscribers(pool.clone());
    subscribers.extend(auth::subscribers(pool.clone(), auth_config));
    let jobs: Vec<Arc<dyn Job>> = vec![
        Arc::new(UnconfirmedUsersJob::new(
            party::purge_unconfirmed_users_usecase(pool.clone()),
        )),
        Arc::new(AuthCleanupJob::new(
            pool.clone(),
            auth::clean_up_usecase(pool.clone()),
        )),
    ];

    let (stop, stopped) = watch::channel(false);
    let mut background = jobs::spawn(pool.clone(), jobs, stopped.clone());
    background.push(tokio::spawn(
        Dispatcher::new(pool.clone(), subscribers).run(stopped),
    ));

    let listener = tokio::net::TcpListener::bind(config.bind_address).await?;
    tracing::info!(address = %config.bind_address, "listening");
    let served = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await;

    let _ = stop.send(true);
    for task in background {
        let _ = task.await;
    }
    served?;
    Ok(())
}

async fn shutdown_signal() {
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate => {}
    }
    tracing::info!("shutting down");
}

fn export_openapi() -> ExitCode {
    let spec = openapi::spec(module_docs());
    let result = serde_json::to_string_pretty(&spec)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            std::fs::write(openapi::spec_path(), format!("{text}\n"))
                .map_err(|error| error.to_string())
        });
    match result {
        Ok(()) => {
            println!("wrote {}", openapi::spec_path().display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("could not write the OpenAPI spec: {error}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct RequeueArgs {
    id: Option<Uuid>,
    event_type: Option<String>,
}

fn parse_requeue_args(args: &[String]) -> Result<RequeueArgs, String> {
    let mut parsed = RequeueArgs {
        id: None,
        event_type: None,
    };
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--id" => {
                parsed.id =
                    Some(Uuid::parse_str(value).map_err(|_| format!("invalid id: {value}"))?);
            }
            "--type" => parsed.event_type = Some(value.clone()),
            _ => return Err(format!("unknown option: {flag}")),
        }
    }
    if parsed.id.is_none() && parsed.event_type.is_none() {
        return Err("usage: requeue-failed --id <uuid> | --type <EventType>".into());
    }
    Ok(parsed)
}

async fn requeue_failed(args: &[String]) -> ExitCode {
    let args = match parse_requeue_args(args) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    let _ = dotenvy::dotenv();
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("missing environment variable DATABASE_URL");
        return ExitCode::FAILURE;
    };
    let result = async {
        let pool = PgPool::connect(&database_url)
            .await
            .map_err(|error| error.to_string())?;
        let mut conn = pool.acquire().await.map_err(|error| error.to_string())?;
        shared_kernel::outbox::requeue(&mut conn, args.id, args.event_type.as_deref())
            .await
            .map_err(|error| error.to_string())
    }
    .await;
    match result {
        Ok(count) => {
            println!("{count} events back in the queue");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("requeue-failed failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn auth_config(config: &Config) -> Result<auth::AuthConfig, ConfigError> {
    auth::AuthConfig::new(
        config.auth_code_secret.clone(),
        config.app_env == AppEnv::Development,
    )
    .map_err(|error| ConfigError::Invalid {
        name: "AUTH_CODE_SECRET",
        reason: error.to_string(),
    })
}

async fn health(State(pool): State<PgPool>) -> StatusCode {
    match sqlx::query("SELECT 1").execute(&pool).await {
        Ok(_) => StatusCode::OK,
        Err(_) => StatusCode::SERVICE_UNAVAILABLE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn parses_requeue_by_id() {
        let id = Uuid::now_v7();

        assert_eq!(
            parse_requeue_args(&args(&["--id", &id.to_string()])),
            Ok(RequeueArgs {
                id: Some(id),
                event_type: None
            })
        );
    }

    #[test]
    fn parses_requeue_by_type_and_id() {
        let id = Uuid::now_v7();

        assert_eq!(
            parse_requeue_args(&args(&["--type", "UserPurged", "--id", &id.to_string()])),
            Ok(RequeueArgs {
                id: Some(id),
                event_type: Some("UserPurged".into())
            })
        );
    }

    #[test]
    fn requeue_needs_an_id_or_a_type() {
        assert!(parse_requeue_args(&[]).is_err());
    }

    #[test]
    fn requeue_rejects_an_invalid_id() {
        assert!(parse_requeue_args(&args(&["--id", "abc"])).is_err());
    }

    #[test]
    fn requeue_rejects_unknown_options_and_missing_values() {
        assert!(parse_requeue_args(&args(&["--all", "x"])).is_err());
        assert!(parse_requeue_args(&args(&["--type"])).is_err());
    }

    fn config(app_env: AppEnv) -> Config {
        Config {
            database_url: "postgres://localhost/unused".into(),
            bind_address: "127.0.0.1:8080".parse().unwrap(),
            app_env,
            allowed_origins: vec![axum::http::HeaderValue::from_static(
                "https://app.example.com",
            )],
            client_ip_header: crate::config::ClientIpHeader::XForwardedFor,
            auth_code_secret: vec![7; 32],
        }
    }

    #[test]
    fn logs_codes_only_in_development() {
        let development = format!("{:?}", auth_config(&config(AppEnv::Development)).unwrap());
        let production = format!("{:?}", auth_config(&config(AppEnv::Production)).unwrap());

        assert!(development.contains("log_codes: true"));
        assert!(production.contains("log_codes: false"));
    }

    #[test]
    fn a_short_auth_secret_is_a_configuration_error() {
        let config = Config {
            auth_code_secret: vec![7; 31],
            ..config(AppEnv::Production)
        };

        assert!(matches!(
            auth_config(&config),
            Err(ConfigError::Invalid {
                name: "AUTH_CODE_SECRET",
                ..
            })
        ));
    }

    #[sqlx::test(migrations = false)]
    #[ignore = "needs the local Postgres (DATABASE_URL)"]
    async fn health_answers_200_when_the_database_answers(pool: PgPool) {
        assert_eq!(health(State(pool)).await, StatusCode::OK);
    }

    #[tokio::test]
    async fn health_answers_503_when_the_database_is_down() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(200))
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();

        assert_eq!(health(State(pool)).await, StatusCode::SERVICE_UNAVAILABLE);
    }
}
