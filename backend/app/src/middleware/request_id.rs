use std::time::Instant;

use axum::extract::{MatchedPath, Request};
use axum::http::HeaderValue;
use axum::middleware::Next;
use axum::response::Response;
use tracing::Instrument;
use uuid::Uuid;

use crate::middleware::audit::short;

pub const HEADER: &str = "x-request-id";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestId(pub Uuid);

pub async fn assign(mut request: Request, next: Next) -> Response {
    let id = Uuid::now_v7();
    let started = Instant::now();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", MatchedPath::as_str)
        .to_string();
    let span = tracing::info_span!(
        "request",
        request_id = %id,
        method = %short(request.method().as_str()),
        route = %route,
    );
    request.extensions_mut().insert(RequestId(id));

    let mut response = next.run(request).instrument(span.clone()).await;

    span.in_scope(|| {
        tracing::info!(
            status = response.status().as_u16(),
            duration_ms = started.elapsed().as_millis() as u64,
            "request handled"
        );
    });

    if let Ok(value) = HeaderValue::from_str(&id.to_string()) {
        response.headers_mut().insert(HEADER, value);
    }

    response
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::routing::any;
    use tower::ServiceExt;

    use super::*;
    use crate::middleware::tests::logs;

    #[tokio::test]
    async fn the_log_line_keeps_at_most_512_characters_of_the_method() {
        let captured = logs::Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let router = Router::new()
            .route("/", any(|| async {}))
            .layer(axum::middleware::from_fn(assign));
        let method = "A".repeat(600);

        for _ in 0..5 {
            tracing::callsite::rebuild_interest_cache();
            let request = Request::builder()
                .method(method.as_str())
                .uri("/")
                .body(Body::empty())
                .unwrap();
            router.clone().oneshot(request).await.unwrap();
            if captured.text().contains("request handled") {
                break;
            }
        }

        let line = captured.text();
        assert!(
            line.contains(&format!("method={}…", &method[..511])),
            "{line}"
        );
        assert!(!line.contains(&method), "{line}");
    }
}
