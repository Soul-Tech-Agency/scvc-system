mod api;
mod attach;
mod catalog;
mod config;
mod corrections;
mod enrichers;
mod generic;
mod http;
mod import_confirm;
mod limits;
mod operations;
mod privacy;
mod stock;
mod tools;
mod writes;

#[cfg(test)]
mod tests;

use std::process::ExitCode;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;

use crate::api::Api;
use crate::catalog::Catalog;
use crate::config::Config;
use crate::limits::{CALLS_PER_MINUTE, Directory, Limiter, Rejected};
use crate::tools::State;

#[tokio::main]
async fn main() -> ExitCode {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    match serve().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = %error, "stopped");
            ExitCode::FAILURE
        }
    }
}

pub fn state(config: &Config) -> Result<State, Box<dyn std::error::Error + Send + Sync>> {
    Ok(State {
        api: Api::new(
            &config.api_internal_url,
            config.introspection_secret.clone(),
        )?,
        catalog: catalog(config)?,
        limiter: Limiter::new(CALLS_PER_MINUTE, Duration::from_secs(60)),
        writes: Limiter::new(writes::WRITES_PER_HOUR, Duration::from_secs(3600)),
        rejected: Rejected::default(),
        directory: Directory::default(),
    })
}

fn catalog(config: &Config) -> Result<Catalog, Box<dyn std::error::Error + Send + Sync>> {
    let catalog = Catalog::embedded()?;
    let catalog = if config.service_contracts_enabled {
        catalog
    } else {
        catalog.without_service_contracts()
    };
    Ok(if config.cameras_enabled {
        catalog
    } else {
        catalog.without_cameras()
    })
}

async fn serve() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let config = Config::from_env()?;
    let state = state(&config)?;
    let listener = TcpListener::bind(config.bind_address).await?;
    let shutdown = CancellationToken::new();
    let router = http::router(config, state, shutdown.clone());
    tracing::info!(address = %listener.local_addr()?, "listening");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        tokio::signal::ctrl_c().await.ok();
        shutdown.cancel();
    })
    .await?;
    Ok(())
}
