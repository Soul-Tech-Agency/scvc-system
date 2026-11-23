mod adapters;
mod config;
mod dispatcher;
mod jobs;
#[cfg(test)]
mod journeys;
mod middleware;
mod openapi;

use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use shared_kernel::events::EventSubscriber;
use shared_kernel::value_objects::{CompanyKind, PermissionKinds};
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;
use tokio::sync::watch;
use utoipa::OpenApi;
use uuid::Uuid;

use crate::adapters::{
    AuditActorDirectory, InventoryHarvestCatalog, InventoryProductCatalog, InventoryStockDirectory,
    PartyCompanyDirectory, PartyMembershipDirectory, PartyPartnerDirectory,
    PartyRecipientDirectory, PartyUserDirectory, WeighingTicketDirectory,
};
use crate::config::{AppEnv, Config, ConfigError};
use crate::dispatcher::Dispatcher;
use crate::jobs::{
    AuditPartitionsJob, AuditUngroupJob, AuthCleanupJob, Job, NotificationRetentionJob,
    ScheduledUserPurgesJob, TicketAlertsJob, TicketStockJob, UnconfirmedUsersJob,
};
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
    std::panic::set_hook(Box::new(log_panic));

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
    vec![
        party::ApiDoc::openapi(),
        auth::ApiDoc::openapi(),
        audit::ApiDoc::openapi(),
        inventory::ApiDoc::openapi(),
        weighing::ApiDoc::openapi(),
        finance::ApiDoc::openapi(),
        dashboard::ApiDoc::openapi(),
    ]
}

fn permission_catalog() -> Arc<[&'static str]> {
    party::PERMISSIONS
        .iter()
        .chain(auth::PERMISSIONS)
        .chain(notification::PERMISSIONS)
        .chain(audit::PERMISSIONS)
        .chain(inventory::PERMISSIONS)
        .chain(weighing::PERMISSIONS)
        .chain(finance::PERMISSIONS)
        .chain(dashboard::PERMISSIONS)
        .copied()
        .collect()
}

fn permission_kinds() -> PermissionKinds {
    let modules: [(&'static [&'static str], &'static [CompanyKind]); 8] = [
        (party::PERMISSIONS, party::COMPANY_KINDS),
        (auth::PERMISSIONS, auth::COMPANY_KINDS),
        (notification::PERMISSIONS, notification::COMPANY_KINDS),
        (audit::PERMISSIONS, audit::COMPANY_KINDS),
        (inventory::PERMISSIONS, inventory::COMPANY_KINDS),
        (weighing::PERMISSIONS, weighing::COMPANY_KINDS),
        (finance::PERMISSIONS, finance::COMPANY_KINDS),
        (dashboard::PERMISSIONS, dashboard::COMPANY_KINDS),
    ];
    PermissionKinds::new(
        modules
            .into_iter()
            .flat_map(|(permissions, kinds)| permissions.iter().map(move |value| (*value, kinds))),
    )
}

async fn serve() -> ExitCode {
    let _ = dotenvy::dotenv();
    let configured = Config::from_env(|name| std::env::var(name).ok()).and_then(|config| {
        let auth_config = auth_config(&config)?;
        let gateway = message_gateway(&config)?;
        Ok((config, auth_config, gateway))
    });
    let (config, auth_config, gateway) = match configured {
        Ok(configured) => configured,
        Err(error) => {
            eprintln!("configuration error: {error}");
            return ExitCode::FAILURE;
        }
    };
    match run(config, auth_config, gateway).await {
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
    gateway: Arc<dyn notification::MessageGateway>,
) -> Result<(), Box<dyn std::error::Error>> {
    if config.app_env == AppEnv::Development {
        tracing::warn!(
            "APP_ENV=development: messages and access codes go to the log instead of being sent; never use it in production"
        );
    }
    let pool = PgPoolOptions::new()
        .max_connections(config.database_max_connections)
        .connect(&config.database_url)
        .await?;
    MIGRATOR.run(&pool).await?;
    party::migrate(&pool).await?;
    auth::migrate(&pool).await?;
    notification::migrate(&pool).await?;
    audit::migrate(&pool).await?;
    inventory::migrate(&pool).await?;
    weighing::migrate(&pool).await?;
    finance::migrate(&pool).await?;
    dashboard::migrate(&pool).await?;

    let audit_partitions: Arc<dyn Job> = Arc::new(AuditPartitionsJob::new(
        audit::ensure_partitions_usecase(pool.clone()),
    ));
    let outcome = jobs::run_required(&pool, audit_partitions.as_ref()).await?;
    tracing::info!(job = audit_partitions.name(), outcome, "job finished");

    let audit_ungroup = AuditUngroupJob::new(audit::ungroup_purged_users_usecase(pool.clone()));
    jobs::run_once(&pool, &audit_ungroup).await;

    let modules = modules(&pool, &auth_config);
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

    let subscribers = subscribers(&pool, auth_config, gateway, config.app_name.clone());
    let jobs: Vec<Arc<dyn Job>> = vec![
        audit_partitions,
        Arc::new(UnconfirmedUsersJob::new(
            party::purge_unconfirmed_users_usecase(pool.clone()),
        )),
        Arc::new(ScheduledUserPurgesJob::new(
            party::start_scheduled_user_purges_usecase(pool.clone(), permission_catalog()),
        )),
        Arc::new(AuthCleanupJob::new(
            pool.clone(),
            auth::clean_up_usecase(pool.clone()),
        )),
        Arc::new(TicketStockJob::new(weighing::request_ticket_stock_usecase(
            pool.clone(),
        ))),
        Arc::new(TicketAlertsJob::new(
            weighing::alert_awaiting_tickets_usecase(pool.clone()),
        )),
        Arc::new(NotificationRetentionJob::new(
            notification::purge_old_deliveries_usecase(pool.clone()),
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

fn log_panic(info: &std::panic::PanicHookInfo<'_>) {
    match info.location() {
        Some(location) => tracing::error!(
            file = location.file(),
            line = location.line(),
            column = location.column(),
            "panicked"
        ),
        None => tracing::error!("panicked"),
    }
}

fn modules(pool: &PgPool, auth_config: &auth::AuthConfig) -> Router {
    let catalog = permission_catalog();
    let kinds = permission_kinds();
    let users: Arc<dyn auth::UserDirectory> = Arc::new(PartyUserDirectory::new(pool.clone()));

    Router::new()
        .merge(restrict_to_kinds(
            party::router(
                pool.clone(),
                catalog.clone(),
                kinds.clone(),
                Arc::new(InventoryStockDirectory::new(pool.clone())),
            ),
            party::COMPANY_KINDS,
        ))
        .merge(restrict_to_kinds(
            auth::router(pool.clone(), users, catalog, kinds, auth_config.clone()),
            auth::COMPANY_KINDS,
        ))
        .merge(restrict_to_kinds(
            audit::router(
                pool.clone(),
                Arc::new(AuditActorDirectory::new(pool.clone())),
            ),
            audit::COMPANY_KINDS,
        ))
        .merge(restrict_to_kinds(
            inventory::router(
                pool.clone(),
                Arc::new(PartyPartnerDirectory::new(pool.clone())),
                Arc::new(PartyMembershipDirectory::new(pool.clone())),
                Arc::new(PartyCompanyDirectory::new(pool.clone())),
            ),
            inventory::COMPANY_KINDS,
        ))
        .merge(restrict_to_kinds(
            weighing::router(
                pool.clone(),
                Arc::new(PartyPartnerDirectory::new(pool.clone())),
                Arc::new(InventoryProductCatalog::new(pool.clone())),
                Arc::new(PartyMembershipDirectory::new(pool.clone())),
                Arc::new(InventoryHarvestCatalog::new(pool.clone())),
            ),
            weighing::COMPANY_KINDS,
        ))
        .merge(restrict_to_kinds(
            finance::router(pool.clone(), finance_ports(pool)),
            finance::COMPANY_KINDS,
        ))
        .merge(restrict_to_kinds(
            dashboard::router(pool.clone()),
            dashboard::COMPANY_KINDS,
        ))
        .method_not_allowed_fallback(|| async { middleware::method_not_allowed() })
        .fallback(|| async { middleware::not_found() })
}

fn subscribers(
    pool: &PgPool,
    auth_config: auth::AuthConfig,
    gateway: Arc<dyn notification::MessageGateway>,
    app_name: String,
) -> Vec<Arc<dyn EventSubscriber>> {
    let mut subscribers = party::subscribers(pool.clone());
    subscribers.extend(auth::subscribers(pool.clone(), auth_config));
    subscribers.extend(notification::subscribers(
        pool.clone(),
        gateway,
        Arc::new(PartyRecipientDirectory::new(pool.clone())),
        notification::NotificationConfig { app_name },
    ));
    subscribers.extend(audit::subscribers(pool.clone()));
    subscribers.extend(inventory::subscribers(
        pool.clone(),
        Arc::new(PartyPartnerDirectory::new(pool.clone())),
    ));
    subscribers.extend(weighing::subscribers(pool.clone()));
    subscribers.extend(finance::subscribers(pool.clone(), finance_ports(pool)));
    subscribers.extend(dashboard::subscribers(pool.clone()));
    subscribers
}

fn finance_ports(pool: &PgPool) -> finance::FinancePorts {
    finance::FinancePorts {
        partners: Arc::new(PartyPartnerDirectory::new(pool.clone())),
        products: Arc::new(InventoryProductCatalog::new(pool.clone())),
        tickets: Arc::new(WeighingTicketDirectory::new(pool.clone())),
        harvests: Arc::new(InventoryHarvestCatalog::new(pool.clone())),
        stock: Arc::new(InventoryStockDirectory::new(pool.clone())),
    }
}

fn message_gateway(config: &Config) -> Result<Arc<dyn notification::MessageGateway>, ConfigError> {
    if config.app_env == AppEnv::Development {
        return Ok(Arc::new(notification::ChannelRouter::new(
            Arc::new(notification::LogGateway::new()),
            Arc::new(notification::LogGateway::new()),
        )));
    }
    let messaging = config
        .messaging
        .as_ref()
        .ok_or(ConfigError::Missing("SMTP_HOST"))?;
    let smtp = notification::SmtpGateway::new(notification::SmtpConfig {
        host: messaging.smtp_host.clone(),
        port: messaging.smtp_port,
        username: messaging.smtp_username.clone(),
        password: messaging.smtp_password.clone(),
        from: messaging.smtp_from.clone(),
    })
    .map_err(|error| ConfigError::Invalid {
        name: "SMTP_*",
        reason: error.to_string(),
    })?;
    let evolution = notification::EvolutionGateway::new(notification::EvolutionConfig {
        api_url: messaging.evolution_api_url.clone(),
        instance: messaging.evolution_instance.clone(),
        instance_token: messaging.evolution_instance_token.clone(),
    })
    .map_err(|error| ConfigError::Invalid {
        name: "EVOLUTION_*",
        reason: error.to_string(),
    })?;
    Ok(Arc::new(notification::ChannelRouter::new(
        Arc::new(smtp),
        Arc::new(evolution),
    )))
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
            database_max_connections: 20,
            bind_address: "127.0.0.1:8080".parse().unwrap(),
            app_env,
            app_name: "Armazém".into(),
            allowed_origins: vec![axum::http::HeaderValue::from_static(
                "https://app.example.com",
            )],
            client_ip_header: crate::config::ClientIpHeader::XForwardedFor,
            auth_code_secret: vec![7; 32],
            messaging: (app_env == AppEnv::Production).then(|| crate::config::Messaging {
                smtp_host: "smtp.example.com".into(),
                smtp_port: 587,
                smtp_username: "mailer".into(),
                smtp_password: "smtp-password".into(),
                smtp_from: "Armazém <no-reply@example.com>".into(),
                evolution_api_url: "https://evolution.example.com".into(),
                evolution_instance: "armazem".into(),
                evolution_instance_token: "token".into(),
            }),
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

    #[derive(Clone, Default)]
    struct Captured(Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Captured {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_panic_hook_logs_the_location_but_never_the_message() {
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .finish();
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(log_panic));

        let result = tracing::subscriber::with_default(subscriber, || {
            std::panic::catch_unwind(|| panic!("secret-payload-123"))
        });

        std::panic::set_hook(previous);
        assert!(result.is_err());
        let output = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        assert!(output.contains("ERROR"));
        assert!(output.contains("panicked"));
        assert!(output.contains("main.rs"));
        assert!(!output.contains("secret-payload-123"));
    }

    #[test]
    fn builds_the_message_gateway_for_each_environment() {
        assert!(message_gateway(&config(AppEnv::Development)).is_ok());
        assert!(message_gateway(&config(AppEnv::Production)).is_ok());
    }

    #[test]
    fn production_never_falls_back_to_the_log_gateway() {
        let config = Config {
            messaging: None,
            ..config(AppEnv::Production)
        };

        assert!(matches!(
            message_gateway(&config),
            Err(ConfigError::Missing("SMTP_HOST"))
        ));
    }

    #[test]
    fn an_invalid_smtp_sender_is_a_configuration_error() {
        let mut config = config(AppEnv::Production);
        if let Some(messaging) = config.messaging.as_mut() {
            messaging.smtp_from = "not an address".into();
        }

        assert!(matches!(
            message_gateway(&config),
            Err(ConfigError::Invalid { name: "SMTP_*", .. })
        ));
    }

    #[test]
    fn an_invalid_evolution_url_is_a_configuration_error() {
        let mut config = config(AppEnv::Production);
        if let Some(messaging) = config.messaging.as_mut() {
            messaging.evolution_api_url = "not a url".into();
        }

        assert!(matches!(
            message_gateway(&config),
            Err(ConfigError::Invalid {
                name: "EVOLUTION_*",
                ..
            })
        ));
    }

    #[test]
    fn the_catalog_has_every_modules_permissions() {
        let catalog = permission_catalog();

        for permission in party::PERMISSIONS
            .iter()
            .chain(auth::PERMISSIONS)
            .chain(audit::PERMISSIONS)
            .chain(inventory::PERMISSIONS)
            .chain(weighing::PERMISSIONS)
            .chain(finance::PERMISSIONS)
        {
            assert!(catalog.contains(permission));
        }
    }

    #[test]
    fn every_catalog_permission_has_company_kinds_and_a_missing_one_fails_closed() {
        use shared_kernel::value_objects::Permission;

        let catalog = permission_catalog();
        let kinds = permission_kinds();
        let listed: Vec<&str> = catalog.iter().copied().collect();

        for value in &listed {
            let permission = Permission::new(value, &listed).unwrap();
            assert!(
                kinds.applies_to(&permission, CompanyKind::Farm)
                    || kinds.applies_to(&permission, CompanyKind::GrainMerchant),
                "{value} applies to no company kind"
            );
        }
        for value in weighing::PERMISSIONS {
            let permission = Permission::new(value, &listed).unwrap();
            assert_eq!(
                kinds.applies_to(&permission, CompanyKind::Farm),
                weighing::COMPANY_KINDS.contains(&CompanyKind::Farm)
            );
        }
        let outside = PermissionKinds::new([]);
        let first = Permission::new(listed[0], &listed).unwrap();
        assert!(!outside.applies_to(&first, CompanyKind::Farm));
        assert!(!outside.applies_to(&first, CompanyKind::GrainMerchant));
    }

    #[tokio::test]
    async fn every_modules_subscribers_are_registered_once() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        let auth_config = auth::AuthConfig::new(vec![7; 32], false).unwrap();
        let gateway = Arc::new(notification::ChannelRouter::new(
            Arc::new(notification::LogGateway::new()),
            Arc::new(notification::LogGateway::new()),
        ));

        let names: Vec<&str> = subscribers(&pool, auth_config, gateway, "SCVC".into())
            .iter()
            .map(|subscriber| subscriber.name())
            .collect();

        let expected = [
            "party.UserConfirmed",
            "party.ContactVerified",
            "party.UserPurgeConfirmed",
            "auth.UserRegistered",
            "auth.UserPurgeRequested",
            "auth.UserRemoved",
            "auth.UserPurged",
            "auth.CompanyRemoved",
            "notification.LoginCodeRequested",
            "notification.MemberAdded",
            "notification.UserPurged",
            "notification.TicketsAwaitingStockDetected",
            "audit.ActionPerformed",
            "audit.RequestHandled",
            "audit.UserPurged",
            "audit.PartnerPurged",
            "inventory.TicketStockRequested",
            "inventory.TicketStockReversalRequested",
            "inventory.PurchaseRegistered",
            "inventory.InputPurchaseRegistered",
            "weighing.PartnerPurged",
            "weighing.ProductPurged",
            "weighing.TicketStockPosted",
            "weighing.TicketStockRejected",
            "weighing.TicketStockReversed",
            "weighing.TicketStockReversalRejected",
            "finance.MovementRegistered",
            "finance.PurchaseRejected",
            "dashboard.MemberRemoved",
            "dashboard.UserPurged",
            "dashboard.CompanyPurged",
        ];
        let unique: std::collections::BTreeSet<&str> = names.iter().copied().collect();
        assert_eq!(unique.len(), names.len());
        assert_eq!(unique, expected.into_iter().collect());
    }

    #[test]
    fn every_permission_in_the_catalog_has_its_company_kinds() {
        let kinds = permission_kinds();

        for value in permission_catalog().iter() {
            let permission =
                shared_kernel::value_objects::Permission::new(value, &permission_catalog())
                    .unwrap();
            assert!(
                [CompanyKind::Farm, CompanyKind::GrainMerchant]
                    .into_iter()
                    .any(|kind| kinds.applies_to(&permission, kind)),
                "{value}"
            );
        }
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

#[cfg(test)]
mod qa_tests {
    use super::*;

    #[test]
    fn the_committed_openapi_json_is_up_to_date() {
        let committed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(openapi::spec_path()).unwrap()).unwrap();

        assert_eq!(committed, openapi::spec(module_docs()));
    }

    #[test]
    fn the_spec_has_the_audit_routes_under_the_company_header() {
        let spec = openapi::spec(module_docs());

        for path in [
            "/request-records",
            "/request-records/{id}",
            "/change-records",
            "/change-records/{id}",
        ] {
            let item = &spec["paths"][path]["get"];
            assert!(item.is_object(), "{path} is missing");
            assert!(
                item["parameters"]
                    .as_array()
                    .is_some_and(|parameters| parameters
                        .iter()
                        .any(|parameter| parameter["name"] == "X-Company-Id")),
                "{path} has no X-Company-Id"
            );
        }
    }

    #[test]
    fn every_route_that_needs_the_active_company_documents_its_header() {
        let spec = openapi::spec(module_docs());
        let has_header = |path: &str, method: &str| {
            let operation = &spec["paths"][path][method];
            assert!(operation.is_object(), "{method} {path} is missing");
            operation["parameters"]
                .as_array()
                .is_some_and(|parameters| {
                    parameters
                        .iter()
                        .any(|parameter| parameter["name"] == "X-Company-Id")
                })
        };

        for (path, method) in [
            ("/me/membership", "get"),
            ("/finance/settings", "patch"),
            ("/titles/{id}/purge", "post"),
            ("/accounts/{id}/purge", "post"),
            ("/tickets/{id}/purge", "post"),
            ("/partners", "get"),
            ("/dashboard", "get"),
            ("/dashboard", "put"),
            ("/dashboard", "delete"),
            ("/dashboard/default", "get"),
            ("/dashboard/default", "put"),
            ("/dashboard/default", "delete"),
        ] {
            assert!(
                has_header(path, method),
                "{method} {path} has no X-Company-Id"
            );
        }
        for (path, method) in [
            ("/me", "get"),
            ("/me/purge", "post"),
            ("/companies", "get"),
            ("/companies", "post"),
            ("/auth/sessions", "get"),
            ("/users", "post"),
        ] {
            assert!(
                !has_header(path, method),
                "{method} {path} has X-Company-Id"
            );
        }
    }

    #[test]
    fn only_the_routes_that_take_the_caller_go_without_the_company_header() {
        let spec = openapi::spec(module_docs());
        let mut without = Vec::new();
        let mut with = 0;
        for (path, item) in spec["paths"].as_object().unwrap() {
            for (method, operation) in item.as_object().unwrap() {
                let documented = operation["parameters"]
                    .as_array()
                    .is_some_and(|parameters| {
                        parameters
                            .iter()
                            .any(|parameter| parameter["name"] == "X-Company-Id")
                    });
                if documented {
                    with += 1;
                } else {
                    without.push(format!("{method} {path}"));
                }
            }
        }
        without.sort();

        assert_eq!(
            without,
            [
                "delete /auth/sessions",
                "delete /auth/sessions/current",
                "delete /auth/sessions/{id}",
                "delete /me",
                "get /auth/sessions",
                "get /companies",
                "get /me",
                "patch /me",
                "post /auth/codes",
                "post /auth/sessions",
                "post /auth/user-purge-confirmations",
                "post /companies",
                "post /me/purge",
                "post /me/purge/cancel",
                "post /users",
            ]
        );
        assert!(with > 100, "{with}");
        for method in ["get", "put", "delete"] {
            for path in ["/dashboard", "/dashboard/default"] {
                let parameters = &spec["paths"][path][method]["parameters"];
                assert_eq!(parameters[0]["name"], "X-Company-Id", "{method} {path}");
                assert_eq!(parameters[0]["in"], "header", "{method} {path}");
            }
        }
    }

    #[test]
    fn the_catalog_holds_no_dashboard_permission_and_the_dashboard_serves_both_kinds() {
        assert!(dashboard::PERMISSIONS.is_empty());
        assert_eq!(
            dashboard::COMPANY_KINDS,
            &[CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }

    #[test]
    fn notification_adds_no_permission_to_the_catalog() {
        assert!(notification::PERMISSIONS.is_empty());
        let catalog = permission_catalog();
        let expected = party::PERMISSIONS.len()
            + auth::PERMISSIONS.len()
            + audit::PERMISSIONS.len()
            + inventory::PERMISSIONS.len()
            + weighing::PERMISSIONS.len()
            + finance::PERMISSIONS.len();
        assert_eq!(catalog.len(), expected);
        let unique: std::collections::BTreeSet<&str> = catalog.iter().copied().collect();
        assert_eq!(unique.len(), catalog.len());
    }
}
