use axum::extract::{Request, State};
use axum::http::HeaderValue;
use axum::http::header::{CACHE_CONTROL, STRICT_TRANSPORT_SECURITY, X_CONTENT_TYPE_OPTIONS};
use axum::middleware::Next;
use axum::response::Response;

use crate::config::Environment;

const NOSNIFF: &str = "nosniff";
const NO_STORE: &str = "no-store";
const HSTS: &str = "max-age=63072000; includeSubDomains";

#[derive(Clone, Copy)]
pub struct ResponseHeaders {
    strict_transport_security: bool,
}

impl ResponseHeaders {
    pub fn new(environment: Environment) -> Self {
        Self {
            strict_transport_security: environment == Environment::Production,
        }
    }
}

pub async fn set(
    State(response_headers): State<ResponseHeaders>,
    request: Request,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static(NOSNIFF));
    headers
        .entry(CACHE_CONTROL)
        .or_insert_with(|| HeaderValue::from_static(NO_STORE));
    if response_headers.strict_transport_security {
        headers.insert(STRICT_TRANSPORT_SECURITY, HeaderValue::from_static(HSTS));
    }

    response
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE, PRAGMA};
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;

    async fn own_headers() -> impl axum::response::IntoResponse {
        (
            [
                (CACHE_CONTROL, "private, max-age=60"),
                (PRAGMA, "no-cache"),
                (CONTENT_TYPE, "application/zip"),
                (CONTENT_DISPOSITION, "attachment; filename=\"export.zip\""),
            ],
            "zip",
        )
    }

    async fn headers_of(environment: Environment, path: &str) -> axum::http::HeaderMap {
        Router::new()
            .route("/plain", get(|| async { "ok" }))
            .route("/own", get(own_headers))
            .layer(axum::middleware::from_fn_with_state(
                ResponseHeaders::new(environment),
                set,
            ))
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap()
            .headers()
            .clone()
    }

    #[tokio::test]
    async fn adds_nosniff_no_store_and_hsts_in_production() {
        let headers = headers_of(Environment::Production, "/plain").await;

        assert_eq!(headers[X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(headers[CACHE_CONTROL], "no-store");
        assert_eq!(
            headers[STRICT_TRANSPORT_SECURITY],
            "max-age=63072000; includeSubDomains"
        );
    }

    #[tokio::test]
    async fn sends_no_hsts_in_development() {
        let headers = headers_of(Environment::Development, "/plain").await;

        assert_eq!(headers[X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(headers[CACHE_CONTROL], "no-store");
        assert!(!headers.contains_key(STRICT_TRANSPORT_SECURITY));
    }

    #[tokio::test]
    async fn keeps_the_headers_a_route_sets_itself() {
        let headers = headers_of(Environment::Production, "/own").await;

        assert_eq!(headers[CACHE_CONTROL], "private, max-age=60");
        assert_eq!(headers.get_all(CACHE_CONTROL).iter().count(), 1);
        assert_eq!(headers[PRAGMA], "no-cache");
        assert_eq!(headers[CONTENT_TYPE], "application/zip");
        assert_eq!(
            headers[CONTENT_DISPOSITION],
            "attachment; filename=\"export.zip\""
        );
        assert_eq!(headers[X_CONTENT_TYPE_OPTIONS], "nosniff");
    }
}
