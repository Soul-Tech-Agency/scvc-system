use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use axum::extract::{MatchedPath, Query, RawPathParams, Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;
use serde_json::{Map, Value};
use shared_kernel::events::{EventEnvelope, RequestHandled};
use shared_kernel::{Actor, Caller, CallerKind, RepositoryError};
use sqlx::PgPool;

use super::client::ClientAddress;
use super::request_id::RequestId;
use crate::config::ClientIpHeader;

const ANONYMIZED: &str = "[anonymized]";
const ANONYMIZED_PARAMS: [&str; 2] = ["search", "document"];
const UNMATCHED: &str = "[unmatched]";

#[async_trait]
pub trait AuditSink: Send + Sync {
    async fn record(&self, event: EventEnvelope) -> Result<(), RepositoryError>;
}

pub struct PgAuditSink {
    pool: PgPool,
}

impl PgAuditSink {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AuditSink for PgAuditSink {
    async fn record(&self, event: EventEnvelope) -> Result<(), RepositoryError> {
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
        shared_kernel::outbox::enqueue_events(&mut conn, &[event]).await
    }
}

#[derive(Clone)]
pub struct AuditState {
    pub sink: Arc<dyn AuditSink>,
    pub client_ip_header: ClientIpHeader,
}

pub async fn record(
    State(state): State<AuditState>,
    matched: Option<MatchedPath>,
    path_params: Result<RawPathParams, axum::extract::rejection::RawPathParamsRejection>,
    request: Request,
    next: Next,
) -> Response {
    let started = Instant::now();
    let (mut parts, body) = request.into_parts();
    let client = ClientAddress::from_parts(&parts, state.client_ip_header);
    parts.extensions.insert(client.clone());
    parts.extensions.insert(auth::ClientInfo {
        ip: client.ip.map(|ip| ip.to_string()),
        user_agent: client.user_agent.clone(),
    });
    let request_id = parts.extensions.get::<RequestId>().map(|RequestId(id)| *id);
    let method = parts.method.clone();
    let route = matched
        .map(|path| path.as_str().to_string())
        .unwrap_or_else(|| UNMATCHED.to_string());
    let params = params(path_params.ok().as_ref(), &parts.uri);

    let response = next.run(Request::from_parts(parts, body)).await;

    let Some(request_id) = request_id else {
        return response;
    };
    let actor = response.extensions().get::<Actor>();
    let caller = actor
        .map(Actor::caller)
        .or_else(|| response.extensions().get::<Caller>())
        .cloned()
        .unwrap_or_else(|| Caller::new(Some(request_id), CallerKind::Anonymous));
    let event = RequestHandled {
        request_id,
        actor: *caller.kind(),
        company_id: actor.map(Actor::company_id),
        method: method.to_string(),
        route,
        params,
        status: response.status().as_u16(),
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        ip: client.ip.map(|ip| ip.to_string()),
        user_agent: client.user_agent,
    };
    let envelope = EventEnvelope::new(&caller, &event);

    match state.sink.record(envelope).await {
        Ok(()) => response,
        Err(error) if method == Method::GET => super::internal(error),
        Err(error) => {
            tracing::error!(error = %error, "failed to record the request");
            response
        }
    }
}

fn params(path: Option<&RawPathParams>, uri: &axum::http::Uri) -> Value {
    let mut map = Map::new();
    let mut put = |key: &str, value: &str| {
        let value = if ANONYMIZED_PARAMS.contains(&key) {
            Value::from(ANONYMIZED)
        } else {
            Value::from(value)
        };
        match map.get_mut(key) {
            Some(Value::Array(values)) => values.push(value),
            Some(existing) => {
                let first = existing.take();
                *existing = Value::Array(vec![first, value]);
            }
            None => {
                map.insert(key.to_string(), value);
            }
        }
    };
    for (key, value) in path.into_iter().flat_map(RawPathParams::iter) {
        put(key, value);
    }
    if let Ok(Query(pairs)) = Query::<Vec<(String, String)>>::try_from_uri(uri) {
        for (key, value) in &pairs {
            put(key, value);
        }
    }
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    use axum::Router;
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::routing::get;
    use serde_json::json;
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;

    #[derive(Default)]
    struct FakeSink {
        events: Mutex<Vec<EventEnvelope>>,
        fail: bool,
    }

    #[async_trait]
    impl AuditSink for FakeSink {
        async fn record(&self, event: EventEnvelope) -> Result<(), RepositoryError> {
            if self.fail {
                return Err(RepositoryError::Unexpected("down".into()));
            }
            self.events.lock().unwrap().push(event);
            Ok(())
        }
    }

    fn app(sink: Arc<FakeSink>, actor: Option<Actor>) -> Router {
        let handler = move || {
            let actor = actor.clone();
            async move {
                let mut response = Response::new(Body::empty());
                if let Some(actor) = actor {
                    response.extensions_mut().insert(actor.caller().clone());
                    response.extensions_mut().insert(actor);
                }
                response
            }
        };
        Router::new()
            .route("/partners/{id}", get(handler.clone()).post(handler))
            .layer(axum::middleware::from_fn_with_state(
                AuditState {
                    sink,
                    client_ip_header: ClientIpHeader::XForwardedFor,
                },
                record,
            ))
            .layer(axum::middleware::from_fn(super::super::request_id::assign))
    }

    fn request(method: &str, uri: &str) -> Request {
        axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("x-forwarded-for", "203.0.113.7")
            .header("user-agent", "agent")
            .body(Body::empty())
            .unwrap()
    }

    fn recorded(sink: &FakeSink) -> RequestHandled {
        sink.events.lock().unwrap()[0].decode().unwrap()
    }

    #[tokio::test]
    async fn records_route_template_params_and_client() {
        let sink = Arc::new(FakeSink::default());
        let id = Uuid::now_v7();

        let response = app(sink.clone(), None)
            .oneshot(request(
                "GET",
                &format!("/partners/{id}?page=2&search=jo%C3%A3o&document=123"),
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let event = recorded(&sink);
        assert_eq!(event.method, "GET");
        assert_eq!(event.route, "/partners/{id}");
        assert_eq!(
            event.params,
            json!({ "id": id.to_string(), "page": "2", "search": "[anonymized]", "document": "[anonymized]" })
        );
        assert_eq!(event.status, 200);
        assert_eq!(event.ip.as_deref(), Some("203.0.113.7"));
        assert_eq!(event.user_agent.as_deref(), Some("agent"));
    }

    #[tokio::test]
    async fn records_the_request_id_sent_in_the_response() {
        let sink = Arc::new(FakeSink::default());

        let response = app(sink.clone(), None)
            .oneshot(request("GET", "/partners/1"))
            .await
            .unwrap();

        let header = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_string();
        assert_eq!(recorded(&sink).request_id.to_string(), header);
    }

    #[tokio::test]
    async fn hands_the_client_info_to_the_handlers() {
        let sink = Arc::new(FakeSink::default());
        let app = Router::new()
            .route(
                "/client",
                get(|request: Request| async move {
                    let info = request
                        .extensions()
                        .get::<auth::ClientInfo>()
                        .cloned()
                        .unwrap();
                    format!("{:?}|{:?}", info.ip, info.user_agent)
                }),
            )
            .layer(axum::middleware::from_fn_with_state(
                AuditState {
                    sink,
                    client_ip_header: ClientIpHeader::XForwardedFor,
                },
                record,
            ))
            .layer(axum::middleware::from_fn(super::super::request_id::assign));

        let response = app.oneshot(request("GET", "/client")).await.unwrap();

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(body, "Some(\"203.0.113.7\")|Some(\"agent\")");
    }

    #[tokio::test]
    async fn keeps_repeated_query_keys() {
        let sink = Arc::new(FakeSink::default());

        app(sink.clone(), None)
            .oneshot(request("GET", "/partners/1?type=producer&type=carrier"))
            .await
            .unwrap();

        assert_eq!(
            recorded(&sink).params["type"],
            json!(["producer", "carrier"])
        );
    }

    #[tokio::test]
    async fn records_unmatched_requests_with_the_marker_as_anonymous() {
        let sink = Arc::new(FakeSink::default());

        let response = app(sink.clone(), None)
            .oneshot(request("GET", "/unknown/ana@example.com"))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let event = recorded(&sink);
        assert_eq!(event.route, "[unmatched]");
        assert_eq!(event.status, 404);
        assert_eq!(event.actor, CallerKind::Anonymous);
        assert_eq!(event.company_id, None);
    }

    #[tokio::test]
    async fn records_actor_and_company_from_the_response() {
        let sink = Arc::new(FakeSink::default());
        let user_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        let actor = Actor::user(None, user_id, company_id, true, BTreeSet::new());

        app(sink.clone(), Some(actor))
            .oneshot(request("GET", "/partners/1"))
            .await
            .unwrap();

        let event = recorded(&sink);
        assert_eq!(event.actor, CallerKind::User(user_id));
        assert_eq!(event.company_id, Some(company_id));
        assert_eq!(sink.events.lock().unwrap()[0].event_type, "RequestHandled");
    }

    #[tokio::test]
    async fn get_fails_with_500_when_the_record_fails() {
        let sink = Arc::new(FakeSink {
            fail: true,
            ..FakeSink::default()
        });

        let response = app(sink, None)
            .oneshot(request("GET", "/partners/1"))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn other_methods_keep_the_response_when_the_record_fails() {
        let sink = Arc::new(FakeSink {
            fail: true,
            ..FakeSink::default()
        });

        let response = app(sink, None)
            .oneshot(request("POST", "/partners/1"))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }
}
