mod api;
mod attach;
mod catalog;
mod config;
mod corrections;
mod discount_mark;
mod do_not_post;
mod enrichers;
mod generic;
mod harvest_record;
mod http;
mod import_confirm;
mod limits;
mod operations;
mod payroll_note;
mod privacy;
mod repeated_title;
mod shutdown;
mod stock;
mod ticket_weight;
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
use crate::shutdown::{Stop, Work};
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
        work: Work::default(),
        search_time: api::TIMEOUT,
    })
}

fn catalog(config: &Config) -> Result<Catalog, Box<dyn std::error::Error + Send + Sync>> {
    let catalog = Catalog::embedded()?;
    Ok(if config.cameras_enabled {
        catalog
    } else {
        catalog.without_cameras()
    })
}

async fn serve() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let signal = shutdown::signal()?;
    let config = Config::from_env()?;
    let state = state(&config)?;
    let listener = TcpListener::bind(config.bind_address).await?;
    let work = state.work.clone();
    let streams = CancellationToken::new();
    let router = http::router(config, state, streams.clone());
    tracing::info!(address = %listener.local_addr()?, "listening");
    let stop = shutdown::serve(listener, router, streams, work, shutdown::DEADLINE, signal).await?;
    if stop == Stop::Finished {
        tracing::info!("stopped gracefully");
    }
    Ok(())
}
