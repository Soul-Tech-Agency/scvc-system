use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::ORIGIN;
use axum::http::{HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use shared_kernel::UseCaseError;

use super::authentication::Identity;

pub async fn check(
    State(allowed_origins): State<Arc<[HeaderValue]>>,
    request: Request,
    next: Next,
) -> Response {
    let changes_data = !matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    let uses_cookie = matches!(
        request.extensions().get::<Identity>(),
        Some(Identity::User { .. })
    );
    if changes_data && uses_cookie {
        let allowed = request
            .headers()
            .get(ORIGIN)
            .is_some_and(|origin| allowed_origins.contains(origin));
        if !allowed {
            return UseCaseError::Forbidden("origin").into_response();
        }
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::Router;
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::routing::any;
    use shared_kernel::value_objects::CompanyKind;
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;

    fn user() -> Identity {
        Identity::User {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        }
    }

    async fn status(identity: Identity, method: &str, origin: Option<&str>) -> StatusCode {
        let origins: Arc<[HeaderValue]> =
            Arc::new([HeaderValue::from_static("https://app.example.com")]);
        let app = Router::new()
            .route("/partners", any(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(origins, check))
            .layer(axum::Extension(identity));
        let mut builder = axum::http::Request::builder()
            .method(method)
            .uri("/partners");
        if let Some(origin) = origin {
            builder = builder.header(ORIGIN, origin);
        }
        app.oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap()
            .status()
    }

    #[tokio::test]
    async fn allows_a_cookie_write_from_an_allowed_origin() {
        assert_eq!(
            status(user(), "POST", Some("https://app.example.com")).await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn rejects_a_cookie_write_from_another_origin() {
        for method in ["POST", "PATCH", "PUT", "DELETE"] {
            assert_eq!(
                status(user(), method, Some("https://evil.example.com")).await,
                StatusCode::FORBIDDEN
            );
        }
    }

    #[tokio::test]
    async fn rejects_a_cookie_write_without_origin() {
        assert_eq!(status(user(), "DELETE", None).await, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn allows_cookie_reads_from_any_origin() {
        assert_eq!(
            status(user(), "GET", Some("https://evil.example.com")).await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn does_not_check_integration_keys() {
        let integration = Identity::Integration {
            key_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            permissions: BTreeSet::new(),
            kind: CompanyKind::Farm,
        };

        assert_eq!(status(integration, "POST", None).await, StatusCode::OK);
    }

    #[tokio::test]
    async fn does_not_check_anonymous_requests() {
        assert_eq!(
            status(Identity::Anonymous, "POST", None).await,
            StatusCode::OK
        );
    }
}
