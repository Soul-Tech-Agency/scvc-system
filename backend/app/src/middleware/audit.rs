use std::time::Instant;

use axum::extract::rejection::RawPathParamsRejection;
use axum::extract::{MatchedPath, RawPathParams, Request, State};
use axum::http::Method;
use axum::http::header::USER_AGENT;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};
use shared_kernel::events::{EventEnvelope, RequestHandled};
use shared_kernel::{Actor, Caller, CallerKind, RepositoryError, UseCaseError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use crate::config::ClientIpHeader;
use crate::middleware::client_ip::client_ip;
use crate::middleware::request_id::RequestId;

const ANONYMIZED: &str = "[anonymized]";
const ANONYMIZED_PARAMS: [&str; 2] = ["search", "document"];

#[derive(Clone)]
pub struct Audit {
    pool: PgPool,
    client_ip_header: ClientIpHeader,
}

impl Audit {
    pub fn new(pool: PgPool, client_ip_header: ClientIpHeader) -> Self {
        Self {
            pool,
            client_ip_header,
        }
    }
}

pub async fn record(
    State(audit): State<Audit>,
    path_params: Result<RawPathParams, RawPathParamsRejection>,
    request: Request,
    next: Next,
) -> Response {
    let started = Instant::now();
    let request_id = request
        .extensions()
        .get::<RequestId>()
        .map_or_else(Uuid::now_v7, |id| id.0);
    let method = request.method().clone();
    let route = request.extensions().get::<MatchedPath>().map_or_else(
        || request.uri().path().to_string(),
        |path| path.as_str().to_string(),
    );
    let path_params: Vec<(String, String)> = path_params
        .map(|params| {
            params
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let query = request.uri().query().map(str::to_string);
    let ip = client_ip(&request, audit.client_ip_header).map(|ip| ip.to_string());
    let user_agent = request
        .headers()
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);

    let response = next.run(request).await;

    let actor = response
        .extensions()
        .get::<Caller>()
        .map_or(CallerKind::Anonymous, |caller| *caller.kind());
    let event = RequestHandled {
        request_id,
        actor,
        company_id: response.extensions().get::<Actor>().map(Actor::company_id),
        method: method.to_string(),
        route,
        params: params(&path_params, query.as_deref()),
        status: response.status().as_u16(),
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        ip,
        user_agent,
    };
    let envelope = EventEnvelope::new(&Caller::new(Some(request_id), actor), &event);

    match write(&audit.pool, envelope).await {
        Ok(()) => response,
        Err(error) => {
            tracing::error!(error = %error, "could not record the request");
            if method == Method::GET {
                UseCaseError::Repository(error).into_response()
            } else {
                response
            }
        }
    }
}

async fn write(pool: &PgPool, envelope: EventEnvelope) -> Result<(), RepositoryError> {
    let mut connection = pool.acquire().await?;
    outbox::enqueue_events(&mut connection, &[envelope]).await
}

fn recorded(name: &str, value: &str) -> Value {
    if ANONYMIZED_PARAMS.contains(&name) {
        Value::String(ANONYMIZED.to_string())
    } else {
        Value::String(value.to_string())
    }
}

fn params(path: &[(String, String)], query: Option<&str>) -> Value {
    let path: Map<String, Value> = path
        .iter()
        .map(|(name, value)| (name.clone(), recorded(name, value)))
        .collect();

    let pairs: Vec<(String, String)> = query
        .and_then(|query| serde_urlencoded::from_str(query).ok())
        .unwrap_or_default();
    let mut query = Map::new();
    for (name, value) in pairs {
        let value = recorded(&name, &value);
        match query.get_mut(&name) {
            Some(Value::Array(values)) => values.push(value),
            Some(existing) => {
                let first = existing.take();
                *existing = Value::Array(vec![first, value]);
            }
            None => {
                query.insert(name, value);
            }
        }
    }

    json!({ "path": path, "query": query })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(values: &[(&str, &str)]) -> Vec<(String, String)> {
        values
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn keeps_the_route_parameters_and_the_query_string() {
        assert_eq!(
            params(
                &pairs(&[("id", "0196f0a0-0000-7000-8000-000000000000")]),
                Some("page=2&per_page=20&type=carrier")
            ),
            json!({
                "path": { "id": "0196f0a0-0000-7000-8000-000000000000" },
                "query": { "page": "2", "per_page": "20", "type": "carrier" }
            })
        );
    }

    #[test]
    fn anonymizes_search_and_document_keeping_the_keys() {
        assert_eq!(
            params(
                &[],
                Some("search=Jo%C3%A3o+da+Silva&document=52998224725&page=1")
            ),
            json!({
                "path": {},
                "query": { "search": ANONYMIZED, "document": ANONYMIZED, "page": "1" }
            })
        );
    }

    #[test]
    fn a_repeated_query_parameter_keeps_every_value() {
        assert_eq!(
            params(&[], Some("type=carrier&type=driver&search=a&search=b")),
            json!({
                "path": {},
                "query": {
                    "type": ["carrier", "driver"],
                    "search": [ANONYMIZED, ANONYMIZED]
                }
            })
        );
    }

    #[test]
    fn without_parameters_both_groups_are_empty() {
        assert_eq!(params(&[], None), json!({ "path": {}, "query": {} }));
    }
}
