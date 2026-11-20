mod adapters;
mod config;
mod dispatcher;
mod jobs;
mod middleware;
mod openapi;

use std::process::ExitCode;

use axum::extract::State;
use axum::http::StatusCode;
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use uuid::Uuid;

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
        None => ExitCode::SUCCESS,
    }
}

fn export_openapi() -> ExitCode {
    let spec = openapi::spec(Vec::new());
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

    #[sqlx::test(migrations = false)]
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
