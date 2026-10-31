use axum::extract::{Request, State};
use axum::http::HeaderName;
use axum::http::HeaderValue;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, STRICT_TRANSPORT_SECURITY, X_CONTENT_TYPE_OPTIONS,
};
use axum::middleware::Next;
use axum::response::Response;

use crate::config::Environment;

const NOSNIFF: &str = "nosniff";
const NO_STORE: &str = "no-store";
const HSTS: &str = "max-age=63072000; includeSubDomains";
const CSP: &str = "default-src 'none'; frame-ancestors 'none'";
const SANDBOX: &str = "sandbox";
const SANDBOXED_CSP: &str = "default-src 'none'; frame-ancestors 'none'; sandbox";
const CORP: &str = "same-site";
const CROSS_ORIGIN_RESOURCE_POLICY: HeaderName =
    HeaderName::from_static("cross-origin-resource-policy");
const DEVELOPMENT_DOCS: [&str; 2] = ["/docs", "/openapi.json"];

#[derive(Clone, Copy)]
pub struct ResponseHeaders {
    environment: Environment,
}

impl ResponseHeaders {
    pub fn new(environment: Environment) -> Self {
        Self { environment }
    }

    fn is_api(&self, path: &str) -> bool {
        self.environment == Environment::Production || !DEVELOPMENT_DOCS.contains(&path)
    }
}

pub async fn set(
    State(response_headers): State<ResponseHeaders>,
    request: Request,
    next: Next,
) -> Response {
    let is_api = response_headers.is_api(request.uri().path());
    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static(NOSNIFF));
    headers
        .entry(CACHE_CONTROL)
        .or_insert_with(|| HeaderValue::from_static(NO_STORE));
    if is_api {
        let sandboxed = headers
            .get(CONTENT_SECURITY_POLICY)
            .is_some_and(|policy| policy == SANDBOX);
        headers.insert(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(if sandboxed { SANDBOXED_CSP } else { CSP }),
        );
        headers.insert(CROSS_ORIGIN_RESOURCE_POLICY, HeaderValue::from_static(CORP));
    }
    if response_headers.environment == Environment::Production {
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
            .route(
                "/sandboxed",
                get(|| async { ([(CONTENT_SECURITY_POLICY, "sandbox")], "pdf") }),
            )
            .route(
                "/loose",
                get(|| async { ([(CONTENT_SECURITY_POLICY, "default-src *")], "ok") }),
            )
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

    async fn headers_of_route(environment: Environment, path: &str) -> axum::http::HeaderMap {
        Router::new()
            .route(path, get(own_headers))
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
    async fn an_api_response_forbids_framing_and_loading_from_other_sites() {
        for environment in [Environment::Production, Environment::Development] {
            let headers = headers_of(environment, "/plain").await;

            assert_eq!(
                headers[CONTENT_SECURITY_POLICY],
                "default-src 'none'; frame-ancestors 'none'"
            );
            assert_eq!(headers["cross-origin-resource-policy"], "same-site");
        }
    }

    #[tokio::test]
    async fn a_download_keeps_its_own_headers_next_to_the_policies() {
        let headers = headers_of(Environment::Production, "/own").await;

        assert_eq!(headers[CONTENT_TYPE], "application/zip");
        assert_eq!(
            headers[CONTENT_DISPOSITION],
            "attachment; filename=\"export.zip\""
        );
        assert_eq!(
            headers[CONTENT_SECURITY_POLICY],
            "default-src 'none'; frame-ancestors 'none'"
        );
        assert_eq!(headers["cross-origin-resource-policy"], "same-site");
    }

    #[tokio::test]
    async fn a_sandboxed_download_keeps_its_sandbox_and_any_other_policy_is_replaced() {
        let sandboxed = headers_of(Environment::Production, "/sandboxed").await;
        let loose = headers_of(Environment::Production, "/loose").await;

        assert_eq!(
            sandboxed[CONTENT_SECURITY_POLICY],
            "default-src 'none'; frame-ancestors 'none'; sandbox"
        );
        assert_eq!(sandboxed.get_all(CONTENT_SECURITY_POLICY).iter().count(), 1);
        assert_eq!(
            loose[CONTENT_SECURITY_POLICY],
            "default-src 'none'; frame-ancestors 'none'"
        );
    }

    #[tokio::test]
    async fn the_development_docs_get_no_content_policy() {
        for path in ["/docs", "/openapi.json"] {
            let headers = headers_of_route(Environment::Development, path).await;

            assert!(!headers.contains_key(CONTENT_SECURITY_POLICY), "{path}");
            assert!(
                !headers.contains_key("cross-origin-resource-policy"),
                "{path}"
            );
            assert_eq!(headers[X_CONTENT_TYPE_OPTIONS], "nosniff", "{path}");
        }
    }
}
