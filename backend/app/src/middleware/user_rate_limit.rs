use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::http::error_response;
use shared_kernel::{Caller, CallerKind};
use uuid::Uuid;

use crate::middleware::assistant_confirmation::Replayed;
use crate::middleware::rate_limit::RateLimiter;

const MEMBERS_LIMIT: usize = 20;
const MEMBERS_WINDOW: Duration = Duration::from_secs(60 * 60);
const CERTIFICATE_LIMIT: usize = 5;
const CERTIFICATE_WINDOW: Duration = Duration::from_secs(10 * 60);
const PRESENCE_LIMIT: usize = 60;
const PRESENCE_WINDOW: Duration = Duration::from_secs(60);
const DUPLICATE_CHECK_LIMIT: usize = 60;
const DUPLICATE_CHECK_WINDOW: Duration = Duration::from_secs(60);
const PREVIEW_LIMIT: usize = 120;
const PREVIEW_WINDOW: Duration = Duration::from_secs(10 * 60);
const UPLOAD_OPEN_LIMIT: usize = 120;
const UPLOAD_OPEN_WINDOW: Duration = Duration::from_secs(10 * 60);
const QUOTING_LIMIT: usize = 120;
const QUOTING_WINDOW: Duration = Duration::from_secs(10 * 60);
const OBSERVATION_LIMIT: usize = 120;
const OBSERVATION_WINDOW: Duration = Duration::from_secs(10 * 60);
const ISSUE_LIMIT: usize = 60;
const ISSUE_WINDOW: Duration = Duration::from_secs(10 * 60);
const ISSUE_PATH: &str = "/printable-forms/issued";
const ISSUE_REFUSAL: &str = "Cada pessoa emite no máximo 60 documentos em 10 minutos. Espere alguns minutos e tente de novo.";

enum Path {
    Exact(&'static str),
    ScalePresence,
    TemplateAction(&'static str),
    PurchaseRequestAction(&'static str),
    PurchaseRequestQuote,
    TimeClockRelease,
}

impl Path {
    fn matches(&self, path: &str) -> bool {
        match self {
            Path::Exact(exact) => *exact == path,
            Path::ScalePresence => {
                let segments: Vec<&str> = path.split('/').collect();
                matches!(
                    segments.as_slice(),
                    ["", "scales", scale, "tickets", ticket, "presence"]
                        if !scale.is_empty() && !ticket.is_empty()
                )
            }
            Path::TimeClockRelease => {
                let segments: Vec<&str> = path.split('/').collect();
                matches!(
                    segments.as_slice(),
                    ["", "employees", id, "time-clock", "release"] if !id.is_empty()
                )
            }
            Path::TemplateAction(action) => {
                let segments: Vec<&str> = path.split('/').collect();
                matches!(
                    segments.as_slice(),
                    ["", "printable-forms", "templates", id, last]
                        if !id.is_empty() && last == action
                )
            }
            Path::PurchaseRequestAction(action) => {
                let segments: Vec<&str> = path.split('/').collect();
                matches!(
                    segments.as_slice(),
                    ["", "purchase-requests", id, last] if !id.is_empty() && last == action
                )
            }
            Path::PurchaseRequestQuote => {
                let segments: Vec<&str> = path.split('/').collect();
                matches!(
                    segments.as_slice(),
                    ["", "purchase-requests", id, "quotes", quote]
                        if !id.is_empty() && !quote.is_empty()
                )
            }
        }
    }
}

struct RouteLimit {
    method: Method,
    path: Path,
    limiter: Arc<RateLimiter<Uuid>>,
    retry_after: u64,
    refunds_no_render: bool,
    counts_keys: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoRender;

#[derive(Clone)]
pub struct UserRateLimit {
    routes: Arc<[RouteLimit]>,
}

impl UserRateLimit {
    pub fn new() -> Self {
        let previews = RateLimiter::shared(PREVIEW_LIMIT, PREVIEW_WINDOW);
        let quoting = RateLimiter::shared(QUOTING_LIMIT, QUOTING_WINDOW);
        let members = RateLimiter::shared(MEMBERS_LIMIT, MEMBERS_WINDOW);
        let observations = RateLimiter::shared(OBSERVATION_LIMIT, OBSERVATION_WINDOW);
        Self {
            routes: Arc::new([
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/members"),
                    limiter: members.clone(),
                    retry_after: MEMBERS_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::TimeClockRelease,
                    limiter: members,
                    retry_after: MEMBERS_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/fiscal-profile/certificate"),
                    limiter: RateLimiter::shared(CERTIFICATE_LIMIT, CERTIFICATE_WINDOW),
                    retry_after: CERTIFICATE_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::PUT,
                    path: Path::ScalePresence,
                    limiter: RateLimiter::shared(PRESENCE_LIMIT, PRESENCE_WINDOW),
                    retry_after: PRESENCE_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/manual-tickets/duplicate-check"),
                    limiter: RateLimiter::shared(DUPLICATE_CHECK_LIMIT, DUPLICATE_CHECK_WINDOW),
                    retry_after: DUPLICATE_CHECK_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/uploads"),
                    limiter: RateLimiter::shared(UPLOAD_OPEN_LIMIT, UPLOAD_OPEN_WINDOW),
                    retry_after: UPLOAD_OPEN_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/printable-forms/templates/document-preview"),
                    limiter: previews.clone(),
                    retry_after: PREVIEW_WINDOW.as_secs(),
                    refunds_no_render: true,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::TemplateAction("issue-preview"),
                    limiter: previews.clone(),
                    retry_after: PREVIEW_WINDOW.as_secs(),
                    refunds_no_render: true,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::TemplateAction("publish"),
                    limiter: previews,
                    retry_after: PREVIEW_WINDOW.as_secs(),
                    refunds_no_render: true,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/card-accounts/preview"),
                    limiter: RateLimiter::shared(PREVIEW_LIMIT, PREVIEW_WINDOW),
                    retry_after: PREVIEW_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/purchase-requests"),
                    limiter: quoting.clone(),
                    retry_after: QUOTING_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: false,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::PurchaseRequestAction("quotes"),
                    limiter: quoting.clone(),
                    retry_after: QUOTING_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: false,
                },
                RouteLimit {
                    method: Method::PATCH,
                    path: Path::PurchaseRequestQuote,
                    limiter: quoting.clone(),
                    retry_after: QUOTING_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: false,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::PurchaseRequestAction("mark"),
                    limiter: quoting.clone(),
                    retry_after: QUOTING_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: false,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::PurchaseRequestAction("unmark"),
                    limiter: quoting,
                    retry_after: QUOTING_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: false,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/observations"),
                    limiter: observations.clone(),
                    retry_after: OBSERVATION_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: false,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/routines"),
                    limiter: observations,
                    retry_after: OBSERVATION_WINDOW.as_secs(),
                    refunds_no_render: false,
                    counts_keys: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact(ISSUE_PATH),
                    limiter: RateLimiter::shared(ISSUE_LIMIT, ISSUE_WINDOW),
                    retry_after: ISSUE_WINDOW.as_secs(),
                    refunds_no_render: true,
                    counts_keys: false,
                },
            ]),
        }
    }
}

fn counted_caller(request: &Request, route: &RouteLimit) -> Option<Uuid> {
    match request.extensions().get::<Caller>().map(Caller::kind) {
        Some(CallerKind::User(id)) => Some(*id),
        Some(CallerKind::Integration(id)) if route.counts_keys => Some(*id),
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
        .find(|route| route.method == request.method() && route.path.matches(request.uri().path()));

    let now = Instant::now();
    let counted = route.and_then(|route| {
        let id = counted_caller(&request, route)?;
        Some((route, id, route.limiter.allow(id, now)))
    });

    if let Some((route, _, false)) = counted {
        if matches!(route.path, Path::ScalePresence) {
            tracing::info!(outcome = "limited_rate", "scale presence report");
        }
        if matches!(route.path, Path::Exact(ISSUE_PATH)) {
            refusal(route.retry_after, ISSUE_REFUSAL)
        } else {
            too_many(route.retry_after)
        }
    } else {
        let response = next.run(request).await;
        if let Some((route, id, _)) = counted
            && (response.extensions().get::<Replayed>().is_some()
                || route.refunds_no_render && response.extensions().get::<NoRender>().is_some())
        {
            route.limiter.refund(&id, now);
        }
        response
    }
}

pub fn too_many(retry_after: u64) -> Response {
    refusal(
        retry_after,
        "Muitas tentativas. Tente novamente mais tarde.",
    )
}

fn refusal(retry_after: u64, message: &str) -> Response {
    let mut response = error_response(StatusCode::TOO_MANY_REQUESTS, "too_many_requests", message);
    response
        .headers_mut()
        .insert(RETRY_AFTER, HeaderValue::from(retry_after));
    response
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::response::IntoResponse;
    use axum::routing::{patch, post, put};
    use tower::ServiceExt;

    use super::*;

    fn router() -> Router {
        Router::new()
            .route("/members", post(|| async { "ok" }).get(|| async { "ok" }))
            .route("/fiscal-profile/certificate", post(|| async { "ok" }))
            .route(
                "/employees/{id}/time-clock/release",
                post(|| async { "ok" }),
            )
            .route("/manual-tickets/duplicate-check", post(|| async { "ok" }))
            .route("/uploads", post(|| async { StatusCode::FORBIDDEN }))
            .route("/card-accounts/preview", post(|| async { "ok" }))
            .route(
                "/printable-forms/templates/document-preview",
                post(|| async { "ok" }),
            )
            .route(
                "/printable-forms/templates/{id}/issue-preview",
                post(|| async { "ok" }),
            )
            .route(
                "/printable-forms/templates/{id}/publish",
                post(|| async { "ok" }),
            )
            .route(
                "/printable-forms/templates/{id}/archive",
                post(|| async { "ok" }),
            )
            .route(
                "/scales/{scale_id}/tickets/{external_id}/presence",
                put(|| async { "ok" }),
            )
            .route(
                "/purchase-requests",
                post(|| async { "ok" }).get(|| async { "ok" }),
            )
            .route(
                "/purchase-requests/{id}",
                patch(|| async { "ok" }).get(|| async { "ok" }),
            )
            .route("/purchase-requests/{id}/{action}", post(|| async { "ok" }))
            .route(
                "/observations",
                post(|| async { "ok" }).get(|| async { "ok" }),
            )
            .route("/observations/{id}", patch(|| async { "ok" }))
            .route("/routines", post(|| async { "ok" }).get(|| async { "ok" }))
            .route(ISSUE_PATH, post(|| async { "ok" }).get(|| async { "ok" }))
            .route(
                "/purchase-requests/{id}/quotes/{quote_id}",
                patch(|| async { "ok" }).delete(|| async { "ok" }),
            )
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
    async fn an_answer_that_only_repeats_a_finished_item_spends_nothing() {
        let router = Router::new()
            .route(
                "/members",
                post(|| async { (axum::Extension(Replayed), "ok") }),
            )
            .layer(axum::middleware::from_fn_with_state(
                UserRateLimit::new(),
                limit,
            ));
        let user = Some(CallerKind::User(Uuid::now_v7()));

        let statuses = statuses(&router, Method::POST, "/members", user, 50).await;

        assert!(statuses.iter().all(|status| *status == StatusCode::OK));
    }

    #[tokio::test]
    async fn releasing_the_time_clock_shares_the_limit_of_adding_a_member() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));
        let release = format!("/employees/{}/time-clock/release", Uuid::now_v7());

        let added = statuses(&router, Method::POST, "/members", user, 12).await;
        let released = statuses(&router, Method::POST, &release, user, 9).await;

        assert!(
            added
                .iter()
                .chain(&released[..8])
                .all(|status| *status == StatusCode::OK)
        );
        assert_eq!(released[8], StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn a_user_checks_sixty_manual_ticket_duplicates_a_minute_and_then_gets_429() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));

        let statuses = statuses(
            &router,
            Method::POST,
            "/manual-tickets/duplicate-check",
            user,
            60,
        )
        .await;
        let refused = router
            .clone()
            .oneshot(call(Method::POST, "/manual-tickets/duplicate-check", user))
            .await
            .unwrap();
        let other = statuses_of_one(&router, "/manual-tickets/duplicate-check").await;

        assert!(statuses.iter().all(|status| *status == StatusCode::OK));
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[RETRY_AFTER], "60");
        assert_eq!(other, StatusCode::OK);
    }

    #[tokio::test]
    async fn a_user_asks_for_an_upload_a_hundred_and_twenty_times_refusals_included() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));

        let statuses = statuses(&router, Method::POST, "/uploads", user, 120).await;
        let refused = router
            .clone()
            .oneshot(call(Method::POST, "/uploads", user))
            .await
            .unwrap();

        assert!(
            statuses
                .iter()
                .all(|status| *status == StatusCode::FORBIDDEN)
        );
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[RETRY_AFTER], "600");
        assert_eq!(
            statuses_of_one(&router, "/uploads").await,
            StatusCode::FORBIDDEN
        );
    }

    async fn statuses_of_one(router: &Router, path: &str) -> StatusCode {
        router
            .clone()
            .oneshot(call(
                Method::POST,
                path,
                Some(CallerKind::User(Uuid::now_v7())),
            ))
            .await
            .unwrap()
            .status()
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
    async fn a_key_reports_sixty_presences_a_minute_across_tickets_and_then_gets_429_with_retry_after()
     {
        let router = router();
        let key = Some(CallerKind::Integration(Uuid::now_v7()));
        let other = Some(CallerKind::Integration(Uuid::now_v7()));
        let mut last = None;

        for index in 0..61 {
            let path = format!("/scales/s/tickets/t%2F{index}/presence");
            last = Some(
                router
                    .clone()
                    .oneshot(call(Method::PUT, &path, key))
                    .await
                    .unwrap(),
            );
            if index < 60 {
                assert_eq!(last.as_ref().unwrap().status(), StatusCode::OK);
            }
        }

        let refused = last.unwrap();
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[RETRY_AFTER], "60");
        let fresh = router
            .clone()
            .oneshot(call(Method::PUT, "/scales/s/tickets/t/presence", other))
            .await
            .unwrap();
        assert_eq!(fresh.status(), StatusCode::OK);
    }

    #[test]
    fn only_the_presence_route_matches_the_presence_path() {
        for path in [
            "/scales/s/tickets/t/presence",
            "/scales/s/tickets/a%2Fb/presence",
        ] {
            assert!(Path::ScalePresence.matches(path), "{path}");
        }
        for path in [
            "/scales/s/tickets/a/b/presence",
            "/scales//tickets/t/presence",
            "/scales/s/tickets//presence",
            "/scales/s/tickets/t",
            "/tickets/t/presence",
        ] {
            assert!(!Path::ScalePresence.matches(path), "{path}");
        }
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

    #[tokio::test]
    async fn each_route_tells_its_own_wait_in_retry_after() {
        let router = router();
        let key = Some(CallerKind::Integration(Uuid::now_v7()));
        let mut last = None;

        for _ in 0..6 {
            last = Some(
                router
                    .clone()
                    .oneshot(call(Method::POST, "/fiscal-profile/certificate", key))
                    .await
                    .unwrap(),
            );
        }

        let refused = last.unwrap();
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[RETRY_AFTER], "600");
    }

    const TEMPLATE: &str = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";

    #[tokio::test]
    async fn a_user_previews_and_publishes_120_documents_in_ten_minutes_and_then_gets_429() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));
        let issue_preview = format!("/printable-forms/templates/{TEMPLATE}/issue-preview");
        let publish = format!("/printable-forms/templates/{TEMPLATE}/publish");

        let mut allowed = statuses(
            &router,
            Method::POST,
            "/printable-forms/templates/document-preview",
            user,
            40,
        )
        .await;
        allowed.extend(statuses(&router, Method::POST, &issue_preview, user, 40).await);
        allowed.extend(statuses(&router, Method::POST, &publish, user, 40).await);
        let refused = router
            .clone()
            .oneshot(call(Method::POST, &issue_preview, user))
            .await
            .unwrap();
        let other_user = statuses(
            &router,
            Method::POST,
            &publish,
            Some(CallerKind::User(Uuid::now_v7())),
            1,
        )
        .await;
        let archive = statuses(
            &router,
            Method::POST,
            &format!("/printable-forms/templates/{TEMPLATE}/archive"),
            user,
            1,
        )
        .await;

        assert!(allowed.iter().all(|status| *status == StatusCode::OK));
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[RETRY_AFTER], "600");
        assert_eq!(other_user, [StatusCode::OK]);
        assert_eq!(archive, [StatusCode::OK]);
    }

    #[tokio::test]
    async fn the_preview_of_the_card_accounts_has_the_limit_of_the_previews_on_its_own_counter() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));
        let preview = "/card-accounts/preview";

        let allowed = statuses(&router, Method::POST, preview, user, 120).await;
        let refused = router
            .clone()
            .oneshot(call(Method::POST, preview, user))
            .await
            .unwrap();
        let document = statuses(
            &router,
            Method::POST,
            "/printable-forms/templates/document-preview",
            user,
            1,
        )
        .await;

        assert!(allowed.iter().all(|status| *status == StatusCode::OK));
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[RETRY_AFTER], "600");
        assert_eq!(document, [StatusCode::OK]);
    }

    fn answering(status: StatusCode, no_render: bool) -> Router {
        let answer = move || async move {
            let mut response = status.into_response();
            if no_render {
                response.extensions_mut().insert(NoRender);
            }
            response
        };
        Router::new()
            .route("/printable-forms/templates/document-preview", post(answer))
            .route(ISSUE_PATH, post(answer))
            .route(
                "/printable-forms/templates/{id}/publish",
                post(|| async { "ok" }),
            )
            .layer(axum::middleware::from_fn_with_state(
                UserRateLimit::new(),
                limit,
            ))
    }

    #[tokio::test]
    async fn a_refusal_marked_as_no_render_gives_the_render_back() {
        for status in [
            StatusCode::SERVICE_UNAVAILABLE,
            StatusCode::PAYLOAD_TOO_LARGE,
            StatusCode::NOT_FOUND,
        ] {
            let router = answering(status, true);
            let user = Some(CallerKind::User(Uuid::now_v7()));
            let publish = format!("/printable-forms/templates/{TEMPLATE}/publish");

            let refused = statuses(
                &router,
                Method::POST,
                "/printable-forms/templates/document-preview",
                user,
                130,
            )
            .await;
            let rendered = statuses(&router, Method::POST, &publish, user, 121).await;
            let not_issued = statuses(&router, Method::POST, ISSUE_PATH, user, 61).await;

            assert!(refused.iter().all(|answer| *answer == status), "{status}");
            assert!(
                not_issued.iter().all(|answer| *answer == status),
                "{status}"
            );
            assert!(
                rendered[..120]
                    .iter()
                    .all(|answer| *answer == StatusCode::OK),
                "{status}"
            );
            assert_eq!(rendered[120], StatusCode::TOO_MANY_REQUESTS, "{status}");
        }
    }

    #[tokio::test]
    async fn an_abandoned_render_without_the_mark_spends_its_hit() {
        let router = answering(StatusCode::SERVICE_UNAVAILABLE, false);
        let user = Some(CallerKind::User(Uuid::now_v7()));

        let answers = statuses(
            &router,
            Method::POST,
            "/printable-forms/templates/document-preview",
            user,
            121,
        )
        .await;

        assert!(
            answers[..120]
                .iter()
                .all(|answer| *answer == StatusCode::SERVICE_UNAVAILABLE)
        );
        assert_eq!(answers[120], StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn a_mark_on_another_route_gives_nothing_back() {
        let router = Router::new()
            .route(
                "/members",
                post(|| async {
                    let mut response = StatusCode::NOT_FOUND.into_response();
                    response.extensions_mut().insert(NoRender);
                    response
                }),
            )
            .layer(axum::middleware::from_fn_with_state(
                UserRateLimit::new(),
                limit,
            ));
        let user = Some(CallerKind::User(Uuid::now_v7()));

        let answers = statuses(&router, Method::POST, "/members", user, 21).await;

        assert_eq!(answers[20], StatusCode::TOO_MANY_REQUESTS);
    }

    fn quoting_writes() -> [(Method, String); 5] {
        let request = format!("/purchase-requests/{TEMPLATE}");
        [
            (Method::POST, "/purchase-requests".to_string()),
            (Method::POST, format!("{request}/quotes")),
            (Method::PATCH, format!("{request}/quotes/{TEMPLATE}")),
            (Method::POST, format!("{request}/mark")),
            (Method::POST, format!("{request}/unmark")),
        ]
    }

    async fn quote_until_the_limit(router: &Router, user: Option<CallerKind>) {
        for (method, path) in quoting_writes() {
            let allowed = statuses(router, method, &path, user, 24).await;
            assert!(
                allowed.iter().all(|status| *status == StatusCode::OK),
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn a_user_makes_120_quoting_writes_in_ten_minutes_across_the_five_routes() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));
        quote_until_the_limit(&router, user).await;

        for (method, path) in quoting_writes() {
            let refused = router
                .clone()
                .oneshot(call(method.clone(), &path, user))
                .await
                .unwrap();
            assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS, "{path}");
            assert_eq!(refused.headers()[RETRY_AFTER], "600", "{path}");
            let other = Some(CallerKind::User(Uuid::now_v7()));
            assert_eq!(
                statuses(&router, method, &path, other, 1).await,
                [StatusCode::OK],
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn a_user_registers_120_observations_in_ten_minutes_on_a_counter_of_its_own() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));
        quote_until_the_limit(&router, user).await;
        let one = format!("/observations/{TEMPLATE}");
        let others = [
            (Method::GET, "/observations"),
            (Method::PATCH, one.as_str()),
        ];
        for (method, path) in &others {
            statuses(&router, method.clone(), path, user, 30).await;
        }

        let allowed = statuses(&router, Method::POST, "/observations", user, 120).await;
        let refused = router
            .clone()
            .oneshot(call(Method::POST, "/observations", user))
            .await
            .unwrap();

        assert!(allowed.iter().all(|status| *status == StatusCode::OK));
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[RETRY_AFTER], "600");
        assert_eq!(
            statuses_of_one(&router, "/observations").await,
            StatusCode::OK
        );
        for (method, path) in others {
            assert_eq!(
                statuses(&router, method, path, user, 1).await,
                [StatusCode::OK],
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn a_person_issues_60_documents_in_ten_minutes_on_a_counter_of_its_own() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));
        let publish = format!("/printable-forms/templates/{TEMPLATE}/publish");
        statuses(&router, Method::GET, ISSUE_PATH, user, 61).await;
        statuses(&router, Method::POST, &publish, user, 121).await;

        let allowed = statuses(&router, Method::POST, ISSUE_PATH, user, 60).await;
        let refused = router
            .clone()
            .oneshot(call(Method::POST, ISSUE_PATH, user))
            .await
            .unwrap();

        assert!(allowed.iter().all(|status| *status == StatusCode::OK));
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[RETRY_AFTER], "600");
        let bytes = axum::body::to_bytes(refused.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            serde_json::json!({ "error": {
                "code": "too_many_requests",
                "message": "Cada pessoa emite no máximo 60 documentos em 10 minutos. Espere alguns minutos e tente de novo."
            } })
        );
        assert_eq!(statuses_of_one(&router, ISSUE_PATH).await, StatusCode::OK);
        assert_eq!(
            statuses(&router, Method::GET, ISSUE_PATH, user, 1).await,
            [StatusCode::OK]
        );
    }

    #[tokio::test]
    async fn registering_routines_spends_the_limit_of_the_observations_also_with_a_key() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));
        let key = Some(CallerKind::Integration(Uuid::now_v7()));
        statuses(&router, Method::GET, "/routines", user, 121).await;
        statuses(&router, Method::POST, "/observations", user, 100).await;

        let by_user = statuses(&router, Method::POST, "/routines", user, 21).await;
        let by_key = statuses(&router, Method::POST, "/routines", key, 121).await;

        for (answers, allowed) in [(by_user, 20), (by_key, 120)] {
            assert!(
                answers[..allowed]
                    .iter()
                    .all(|status| *status == StatusCode::OK)
            );
            assert_eq!(answers[allowed], StatusCode::TOO_MANY_REQUESTS);
        }
        assert_eq!(
            statuses(&router, Method::POST, "/observations", user, 1).await,
            [StatusCode::TOO_MANY_REQUESTS]
        );
    }

    #[tokio::test]
    async fn an_integration_key_has_no_limit_of_observations() {
        let router = router();
        let key = Some(CallerKind::Integration(Uuid::now_v7()));

        let answers = statuses(&router, Method::POST, "/observations", key, 121).await;

        assert!(answers.iter().all(|status| *status == StatusCode::OK));
    }

    #[tokio::test]
    async fn an_assistant_spends_the_quoting_budget_of_its_member() {
        let router = router();
        let member = CallerKind::User(Uuid::now_v7());
        quote_until_the_limit(&router, Some(member)).await;

        let mut request = call(Method::POST, "/purchase-requests", None);
        request
            .extensions_mut()
            .insert(Caller::new(None, member).with_assistant_connection(Uuid::now_v7()));
        let refused = router.clone().oneshot(request).await.unwrap();

        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn an_integration_key_has_no_quoting_budget() {
        let router = router();
        let key = Some(CallerKind::Integration(Uuid::now_v7()));

        for (method, path) in quoting_writes() {
            let answers = statuses(&router, method, &path, key, 121).await;
            assert!(
                answers.iter().all(|status| *status == StatusCode::OK),
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn the_other_procurement_routes_neither_spend_nor_need_the_quoting_budget() {
        let router = router();
        let user = Some(CallerKind::User(Uuid::now_v7()));
        let request = format!("/purchase-requests/{TEMPLATE}");
        let others = [
            (Method::GET, "/purchase-requests".to_string()),
            (Method::GET, request.clone()),
            (Method::PATCH, request.clone()),
            (Method::POST, format!("{request}/choose")),
            (Method::POST, format!("{request}/buy")),
            (Method::DELETE, format!("{request}/quotes/{TEMPLATE}")),
        ];

        for (method, path) in &others {
            let answers = statuses(&router, method.clone(), path, user, 30).await;
            assert!(
                answers.iter().all(|status| *status == StatusCode::OK),
                "{path}"
            );
        }
        quote_until_the_limit(&router, user).await;
        for (method, path) in others {
            assert_eq!(
                statuses(&router, method, &path, user, 1).await,
                [StatusCode::OK],
                "{path}"
            );
        }
    }
}
