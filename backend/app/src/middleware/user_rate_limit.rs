use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::http::error_response;
use shared_kernel::{Caller, CallerKind};
use uuid::Uuid;

use crate::middleware::rate_limit::RateLimiter;

const MEMBERS_LIMIT: usize = 20;
const MEMBERS_WINDOW: Duration = Duration::from_secs(60 * 60);
const CERTIFICATE_LIMIT: usize = 5;
const CERTIFICATE_WINDOW: Duration = Duration::from_secs(10 * 60);

struct RouteLimit {
    method: Method,
    path: &'static str,
    limiter: RateLimiter<Uuid>,
}

#[derive(Clone)]
pub struct UserRateLimit {
    routes: Arc<[RouteLimit]>,
}

impl UserRateLimit {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            routes: Arc::new([
                RouteLimit {
                    method: Method::POST,
                    path: "/members",
                    limiter: RateLimiter::new(MEMBERS_LIMIT, MEMBERS_WINDOW, now),
                },
                RouteLimit {
                    method: Method::POST,
                    path: "/fiscal-profile/certificate",
                    limiter: RateLimiter::new(CERTIFICATE_LIMIT, CERTIFICATE_WINDOW, now),
                },
            ]),
        }
    }
}

fn caller_id(request: &Request) -> Option<Uuid> {
    match request.extensions().get::<Caller>().map(Caller::kind) {
        Some(CallerKind::User(id) | CallerKind::Integration(id)) => Some(*id),
        _ => None,
    }
}

pub async fn limit(
    State(user_rate_limit): State<UserRateLimit>,
    request: Request,
    next: Next,
) -> Response {
    let route = user_rate_limit
        .routes
        .iter()
        .find(|route| route.method == request.method() && route.path == request.uri().path());

    let allowed = match (route, caller_id(&request)) {
        (Some(route), Some(id)) => route.limiter.allow(id, Instant::now()),
        _ => true,
    };

    if allowed {
        next.run(request).await
    } else {
        error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_requests",
            "Muitas tentativas. Tente novamente mais tarde.",
        )
    }
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::routing::post;
    use tower::ServiceExt;

    use super::*;

    fn router() -> Router {
        Router::new()
            .route("/members", post(|| async { "ok" }).get(|| async { "ok" }))
            .route("/fiscal-profile/certificate", post(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(
                UserRateLimit::new(),
                limit,
            ))
    }

    fn call(method: Method, path: &str, caller: Option<CallerKind>) -> Request<Body> {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .unwrap();
        if let Some(kind) = caller {
            request.extensions_mut().insert(Caller::new(None, kind));
        }
        request
    }

    async fn statuses(
        router: &Router,
        method: Method,
        path: &str,
        caller: Option<CallerKind>,
        times: usize,
    ) -> Vec<StatusCode> {
        let mut statuses = Vec::new();
        for _ in 0..times {
            let response = router
                .clone()
                .oneshot(call(method.clone(), path, caller))
                .await
                .unwrap();
            statuses.push(response.status());
        }
        statuses
    }

    #[tokio::test]
    async fn a_user_adds_twenty_members_and_then_gets_429() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));

        let statuses = statuses(&router, Method::POST, "/members", user, 21).await;

        assert!(
            statuses[..20]
                .iter()
                .all(|status| *status == StatusCode::OK)
        );
        assert_eq!(statuses[20], StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn a_user_uploads_five_certificates_and_then_gets_429() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));

        let statuses = statuses(
            &router,
            Method::POST,
            "/fiscal-profile/certificate",
            user,
            6,
        )
        .await;

        assert!(statuses[..5].iter().all(|status| *status == StatusCode::OK));
        assert_eq!(statuses[5], StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn the_429_has_the_error_body() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));
        statuses(
            &router,
            Method::POST,
            "/fiscal-profile/certificate",
            user,
            5,
        )
        .await;

        let response = router
            .clone()
            .oneshot(call(Method::POST, "/fiscal-profile/certificate", user))
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();

        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            serde_json::json!({ "error": {
                "code": "too_many_requests",
                "message": "Muitas tentativas. Tente novamente mais tarde."
            } })
        );
    }

    #[tokio::test]
    async fn each_user_has_a_budget_of_its_own() {
        let router = router();
        let ana = Some(CallerKind::User(Uuid::now_v7()));
        let bruno = Some(CallerKind::User(Uuid::now_v7()));
        statuses(&router, Method::POST, "/fiscal-profile/certificate", ana, 6).await;

        let statuses = statuses(
            &router,
            Method::POST,
            "/fiscal-profile/certificate",
            bruno,
            5,
        )
        .await;

        assert!(statuses.iter().all(|status| *status == StatusCode::OK));
    }

    #[tokio::test]
    async fn each_route_has_a_budget_of_its_own() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));
        statuses(
            &router,
            Method::POST,
            "/fiscal-profile/certificate",
            user,
            6,
        )
        .await;

        let statuses = statuses(&router, Method::POST, "/members", user, 20).await;

        assert!(statuses.iter().all(|status| *status == StatusCode::OK));
    }

    #[tokio::test]
    async fn an_integration_key_is_limited_like_a_user() {
        let router = router();
        let key = Some(CallerKind::Integration(Uuid::now_v7()));

        let statuses = statuses(&router, Method::POST, "/members", key, 21).await;

        assert_eq!(statuses[20], StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn other_methods_and_anonymous_callers_are_not_counted() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));

        let reads = statuses(&router, Method::GET, "/members", user, 25).await;
        let anonymous = statuses(
            &router,
            Method::POST,
            "/members",
            Some(CallerKind::Anonymous),
            25,
        )
        .await;
        let without_caller = statuses(&router, Method::POST, "/members", None, 25).await;
        let writes = statuses(&router, Method::POST, "/members", user, 20).await;

        for statuses in [reads, anonymous, without_caller, writes] {
            assert!(statuses.iter().all(|status| *status == StatusCode::OK));
        }
    }
}
