use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::http::error_response;
use shared_kernel::{Actor, Caller, CallerKind};
use uuid::Uuid;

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
const ISSUE_PATH: &str = "/printable-forms/issued";
const ISSUE_PERMISSION: &str = "printable_form:issue";
const ISSUE_MEMBER_LIMIT: usize = 120;
const ISSUE_COMPANY_LIMIT: usize = 240;
const ISSUE_WINDOW: Duration = Duration::from_secs(10 * 60);
const UPLOAD_OPEN_LIMIT: usize = 120;
const UPLOAD_OPEN_WINDOW: Duration = Duration::from_secs(10 * 60);

enum Path {
    Exact(&'static str),
    ScalePresence,
    TemplateAction(&'static str),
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
            Path::TemplateAction(action) => {
                let segments: Vec<&str> = path.split('/').collect();
                matches!(
                    segments.as_slice(),
                    ["", "printable-forms", "templates", id, last]
                        if !id.is_empty() && last == action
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoRender;

struct IssueLimit {
    members: Arc<RateLimiter<(Uuid, Uuid)>>,
    companies: Arc<RateLimiter<Uuid>>,
}

impl IssueLimit {
    fn new() -> Self {
        Self {
            members: RateLimiter::shared(ISSUE_MEMBER_LIMIT, ISSUE_WINDOW),
            companies: RateLimiter::shared(ISSUE_COMPANY_LIMIT, ISSUE_WINDOW),
        }
    }

    fn allow(&self, issuer: &Issuer, now: Instant) -> bool {
        if !self.members.allow(issuer.member(), now) {
            return false;
        }
        let allowed = !issuer.may_issue || self.companies.allow(issuer.company_id, now);
        if !allowed {
            self.members.refund(&issuer.member(), now);
        }
        allowed
    }

    fn refund(&self, issuer: &Issuer, at: Instant) {
        self.members.refund(&issuer.member(), at);
        if issuer.may_issue {
            self.companies.refund(&issuer.company_id, at);
        }
    }
}

struct Issuer {
    company_id: Uuid,
    user_id: Uuid,
    may_issue: bool,
}

impl Issuer {
    fn member(&self) -> (Uuid, Uuid) {
        (self.company_id, self.user_id)
    }
}

#[derive(Clone)]
pub struct UserRateLimit {
    routes: Arc<[RouteLimit]>,
    issues: Arc<IssueLimit>,
}

impl UserRateLimit {
    pub fn new() -> Self {
        let previews = RateLimiter::shared(PREVIEW_LIMIT, PREVIEW_WINDOW);
        Self {
            issues: Arc::new(IssueLimit::new()),
            routes: Arc::new([
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/members"),
                    limiter: RateLimiter::shared(MEMBERS_LIMIT, MEMBERS_WINDOW),
                    retry_after: MEMBERS_WINDOW.as_secs(),
                    refunds_no_render: false,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/fiscal-profile/certificate"),
                    limiter: RateLimiter::shared(CERTIFICATE_LIMIT, CERTIFICATE_WINDOW),
                    retry_after: CERTIFICATE_WINDOW.as_secs(),
                    refunds_no_render: false,
                },
                RouteLimit {
                    method: Method::PUT,
                    path: Path::ScalePresence,
                    limiter: RateLimiter::shared(PRESENCE_LIMIT, PRESENCE_WINDOW),
                    retry_after: PRESENCE_WINDOW.as_secs(),
                    refunds_no_render: false,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/manual-tickets/duplicate-check"),
                    limiter: RateLimiter::shared(DUPLICATE_CHECK_LIMIT, DUPLICATE_CHECK_WINDOW),
                    retry_after: DUPLICATE_CHECK_WINDOW.as_secs(),
                    refunds_no_render: false,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/uploads"),
                    limiter: RateLimiter::shared(UPLOAD_OPEN_LIMIT, UPLOAD_OPEN_WINDOW),
                    retry_after: UPLOAD_OPEN_WINDOW.as_secs(),
                    refunds_no_render: false,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::Exact("/printable-forms/templates/document-preview"),
                    limiter: previews.clone(),
                    retry_after: PREVIEW_WINDOW.as_secs(),
                    refunds_no_render: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::TemplateAction("issue-preview"),
                    limiter: previews.clone(),
                    retry_after: PREVIEW_WINDOW.as_secs(),
                    refunds_no_render: true,
                },
                RouteLimit {
                    method: Method::POST,
                    path: Path::TemplateAction("publish"),
                    limiter: previews,
                    retry_after: PREVIEW_WINDOW.as_secs(),
                    refunds_no_render: true,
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

fn issuer(request: &Request) -> Option<Issuer> {
    if request.method() != Method::POST || request.uri().path() != ISSUE_PATH {
        return None;
    }
    let actor = request.extensions().get::<Actor>()?;
    Some(Issuer {
        company_id: actor.company_id(),
        user_id: actor.user_id()?,
        may_issue: actor.has(ISSUE_PERMISSION),
    })
}

fn too_many(retry_after: u64) -> Response {
    let mut response = error_response(
        StatusCode::TOO_MANY_REQUESTS,
        "too_many_requests",
        "Muitas tentativas. Tente novamente mais tarde.",
    );
    response
        .headers_mut()
        .insert(RETRY_AFTER, HeaderValue::from(retry_after));
    response
}

async fn limit_issue(
    issues: &IssueLimit,
    issuer: Issuer,
    request: Request,
    next: Next,
) -> Response {
    let now = Instant::now();
    if !issues.allow(&issuer, now) {
        return too_many(ISSUE_WINDOW.as_secs());
    }
    let response = next.run(request).await;
    if response.extensions().get::<NoRender>().is_some() {
        issues.refund(&issuer, now);
    }
    response
}

pub async fn limit(
    State(user_rate_limit): State<UserRateLimit>,
    request: Request,
    next: Next,
) -> Response {
    if let Some(issuer) = issuer(&request) {
        return limit_issue(&user_rate_limit.issues, issuer, request, next).await;
    }

    let route = user_rate_limit
        .routes
        .iter()
        .find(|route| route.method == request.method() && route.path.matches(request.uri().path()));

    let now = Instant::now();
    let Some((route, id)) = route.zip(caller_id(&request)) else {
        return next.run(request).await;
    };

    if route.limiter.allow(id, now) {
        let response = next.run(request).await;
        if route.refunds_no_render && response.extensions().get::<NoRender>().is_some() {
            route.limiter.refund(&id, now);
        }
        response
    } else {
        if matches!(route.path, Path::ScalePresence) {
            tracing::info!(outcome = "limited_rate", "scale presence report");
        }
        too_many(route.retry_after)
    }
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::response::IntoResponse;
    use axum::routing::{post, put};
    use tower::ServiceExt;

    use super::*;

    fn router() -> Router {
        Router::new()
            .route("/members", post(|| async { "ok" }).get(|| async { "ok" }))
            .route("/fiscal-profile/certificate", post(|| async { "ok" }))
            .route("/manual-tickets/duplicate-check", post(|| async { "ok" }))
            .route("/uploads", post(|| async { StatusCode::FORBIDDEN }))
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

    fn answering(status: StatusCode, no_render: bool) -> Router {
        Router::new()
            .route(
                "/printable-forms/templates/document-preview",
                post(move || async move {
                    let mut response = status.into_response();
                    if no_render {
                        response.extensions_mut().insert(NoRender);
                    }
                    response
                }),
            )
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

            assert!(refused.iter().all(|answer| *answer == status), "{status}");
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

    fn issuing(company_id: Uuid, user_id: Uuid, permissions: &[&str]) -> Request<Body> {
        let mut request = call(Method::POST, ISSUE_PATH, Some(CallerKind::User(user_id)));
        request.extensions_mut().insert(Actor::user(
            None,
            user_id,
            company_id,
            false,
            permissions.iter().map(ToString::to_string).collect(),
        ));
        request
    }

    fn issue_router(answer: fn() -> Response) -> Router {
        Router::new()
            .route(
                ISSUE_PATH,
                post(move || async move { answer() }).get(|| async { "ok" }),
            )
            .layer(axum::middleware::from_fn_with_state(
                UserRateLimit::new(),
                limit,
            ))
    }

    async fn issue(router: &Router, company_id: Uuid, user_id: Uuid) -> Response {
        router
            .clone()
            .oneshot(issuing(company_id, user_id, &[ISSUE_PERMISSION]))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_member_issues_a_hundred_and_twenty_documents_and_then_gets_429() {
        let router = issue_router(|| "ok".into_response());
        let (company, member) = (Uuid::now_v7(), Uuid::now_v7());

        for _ in 0..120 {
            assert_eq!(
                issue(&router, company, member).await.status(),
                StatusCode::OK
            );
        }
        let refused = issue(&router, company, member).await;

        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[RETRY_AFTER], "600");
        let colleague = issue(&router, company, Uuid::now_v7()).await;
        assert_eq!(colleague.status(), StatusCode::OK);
        let elsewhere = issue(&router, Uuid::now_v7(), member).await;
        assert_eq!(elsewhere.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn a_company_issues_two_hundred_and_forty_documents_and_then_gets_429() {
        let router = issue_router(|| "ok".into_response());
        let company = Uuid::now_v7();

        for member in [Uuid::now_v7(), Uuid::now_v7()] {
            for _ in 0..120 {
                assert_eq!(
                    issue(&router, company, member).await.status(),
                    StatusCode::OK
                );
            }
        }

        let refused = issue(&router, company, Uuid::now_v7()).await;
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        let other = issue(&router, Uuid::now_v7(), Uuid::now_v7()).await;
        assert_eq!(other.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn an_issue_that_never_rendered_gives_its_request_back() {
        let router = issue_router(|| {
            let mut response = StatusCode::SERVICE_UNAVAILABLE.into_response();
            response.extensions_mut().insert(NoRender);
            response
        });
        let (company, member) = (Uuid::now_v7(), Uuid::now_v7());

        for _ in 0..250 {
            assert_eq!(
                issue(&router, company, member).await.status(),
                StatusCode::SERVICE_UNAVAILABLE
            );
        }
    }

    #[test]
    fn a_request_the_company_limit_refuses_does_not_spend_the_members() {
        let issues = IssueLimit {
            members: Arc::new(RateLimiter::new(2, ISSUE_WINDOW)),
            companies: Arc::new(RateLimiter::new(1, ISSUE_WINDOW)),
        };
        let company_id = Uuid::now_v7();
        let member = || Issuer {
            company_id,
            user_id: Uuid::now_v7(),
            may_issue: true,
        };
        let (ana, bruno) = (member(), member());
        let now = Instant::now();

        assert!(issues.allow(&ana, now));
        for _ in 0..3 {
            assert!(!issues.allow(&bruno, now));
        }
        issues.refund(&ana, now);

        assert!(issues.allow(&bruno, now));
    }

    #[tokio::test]
    async fn a_member_without_the_permission_does_not_spend_the_companys_budget() {
        let router = issue_router(|| StatusCode::FORBIDDEN.into_response());
        let company = Uuid::now_v7();

        for member in [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()] {
            for _ in 0..120 {
                let response = router
                    .clone()
                    .oneshot(issuing(company, member, &[]))
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::FORBIDDEN);
            }
        }

        let allowed = issue(&router, company, Uuid::now_v7()).await;
        assert_eq!(allowed.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn listing_the_issued_documents_is_not_limited() {
        let router = issue_router(|| "ok".into_response());
        let user = Some(CallerKind::User(Uuid::now_v7()));

        let statuses = statuses(&router, Method::GET, ISSUE_PATH, user, 130).await;

        assert!(statuses.iter().all(|status| *status == StatusCode::OK));
    }
}
