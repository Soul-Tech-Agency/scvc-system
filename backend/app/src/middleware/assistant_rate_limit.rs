use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::Actor;
use shared_kernel::http::error_response;
use sqlx::PgPool;
use uuid::Uuid;

use crate::middleware::caller::AssistantCall;
use crate::middleware::rate_limit::RateLimiter;

pub const TOO_MANY: &str = "Muitas solicitações do assistente. Tente novamente em instantes.";
const LIMIT: usize = 60;
pub const WINDOW: Duration = Duration::from_secs(60);
const WRITE_LIMIT: usize = 300;
const WRITE_WINDOW: Duration = Duration::from_secs(3600);
pub const EMPLOYEES_PATH: &str = "/assistant/employees";

#[derive(Clone)]
pub struct AssistantRateLimit {
    pool: PgPool,
    members: Arc<RateLimiter<(Uuid, Uuid)>>,
    companies: Arc<RateLimiter<Uuid>>,
    member_writes: Arc<RateLimiter<(Uuid, Uuid)>>,
    company_writes: Arc<RateLimiter<Uuid>>,
}

impl AssistantRateLimit {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            members: RateLimiter::shared(LIMIT, WINDOW),
            companies: RateLimiter::shared(LIMIT, WINDOW),
            member_writes: RateLimiter::shared(WRITE_LIMIT, WRITE_WINDOW),
            company_writes: RateLimiter::shared(WRITE_LIMIT, WRITE_WINDOW),
        }
    }
}

#[derive(Clone)]
pub struct MinuteBudget {
    keys: Arc<RateLimiter<Uuid>>,
}

impl MinuteBudget {
    pub fn new() -> Self {
        Self {
            keys: RateLimiter::shared(LIMIT, WINDOW),
        }
    }

    pub fn allow(&self, key: Uuid) -> bool {
        self.keys.allow(key, Instant::now())
    }
}

pub fn too_many(window: Duration) -> Response {
    let mut response = error_response(StatusCode::TOO_MANY_REQUESTS, "too_many_requests", TOO_MANY);
    response
        .headers_mut()
        .insert(RETRY_AFTER, HeaderValue::from(window.as_secs()));
    response
}

fn assistant_of(request: &Request) -> Option<(Uuid, Uuid)> {
    let actor = request.extensions().get::<Actor>()?;
    actor.caller().assistant_connection_id()?;
    Some((actor.company_id(), actor.user_id()?))
}

/// A write under a confirmation of the caller's own, already bound to at most 100 items, counts
/// only in the hourly budget; any other token, or one that can't be checked, counts as a call too.
async fn is_confirmed(pool: &PgPool, actor: Option<Actor>, header: Option<String>) -> bool {
    let (Some(actor), Some(header)) = (actor, header) else {
        return false;
    };
    match auth::holds_confirmation(pool, &actor, &header).await {
        Ok(confirmed) => confirmed,
        Err(error) => {
            tracing::error!(%error, "assistant confirmation lookup failed");
            false
        }
    }
}

pub async fn limit(
    State(rate_limit): State<AssistantRateLimit>,
    request: Request,
    next: Next,
) -> Response {
    let refused = match assistant_of(&request) {
        Some((company_id, user_id)) if request.uri().path() != EMPLOYEES_PATH => {
            let writes = match request.extensions().get::<AssistantCall>() {
                Some(call) => crate::assistant_gate::is_write(call.operation.class),
                None => !matches!(*request.method(), Method::GET | Method::HEAD),
            };
            let header = request
                .headers()
                .get(auth::CONFIRMATION_HEADER)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string);
            let actor = request.extensions().get::<Actor>().cloned();
            let now = Instant::now();
            let member = (company_id, user_id);
            let has_room = !writes
                || (rate_limit.member_writes.has_room(&member, now)
                    && rate_limit.company_writes.has_room(&company_id, now));
            if !has_room {
                Some(WRITE_WINDOW)
            } else if !(writes && is_confirmed(&rate_limit.pool, actor, header).await)
                && !(rate_limit.members.allow(member, now)
                    && rate_limit.companies.allow(company_id, now))
            {
                Some(WINDOW)
            } else if writes
                && !(rate_limit.member_writes.allow(member, now)
                    && rate_limit.company_writes.allow(company_id, now))
            {
                Some(WRITE_WINDOW)
            } else {
                None
            }
        }
        _ => None,
    };

    match refused {
        Some(window) => too_many(window),
        None => next.run(request).await,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::Router;
    use axum::body::Body;
    use axum::routing::{get, post};
    use tower::ServiceExt;

    use super::*;

    fn rate_limit() -> AssistantRateLimit {
        AssistantRateLimit::new(PgPool::connect_lazy("postgres://localhost/unused").unwrap())
    }

    fn router() -> Router {
        Router::new()
            .route("/things", get(|| async { "ok" }).post(|| async { "ok" }))
            .route(EMPLOYEES_PATH, get(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(rate_limit(), limit))
    }

    fn actor(company_id: Uuid, user_id: Uuid, assistant: bool) -> Actor {
        let actor = Actor::user(None, user_id, company_id, false, BTreeSet::new());
        if assistant {
            actor.with_assistant_connection(Uuid::now_v7())
        } else {
            actor
        }
    }

    async fn statuses(router: &Router, path: &str, actor: &Actor, times: usize) -> Vec<StatusCode> {
        let mut statuses = Vec::new();
        for _ in 0..times {
            let response = router
                .clone()
                .oneshot(
                    Request::get(path)
                        .extension(actor.clone())
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            statuses.push(response.status());
        }
        statuses
    }

    #[tokio::test]
    async fn a_member_s_assistant_makes_sixty_calls_a_minute_and_then_gets_429() {
        let router = router();
        let ana = actor(Uuid::now_v7(), Uuid::now_v7(), true);

        let statuses = statuses(&router, "/things", &ana, 61).await;

        assert!(
            statuses[..60]
                .iter()
                .all(|status| *status == StatusCode::OK)
        );
        assert_eq!(statuses[60], StatusCode::TOO_MANY_REQUESTS);
        let refused = router
            .oneshot(
                Request::get("/things")
                    .extension(ana)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(refused.headers()[RETRY_AFTER], "60");
    }

    #[tokio::test]
    async fn the_company_s_budget_stops_every_member_s_assistant() {
        let router = router();
        let company_id = Uuid::now_v7();
        let ana = actor(company_id, Uuid::now_v7(), true);
        let bruno = actor(company_id, Uuid::now_v7(), true);
        let other = actor(Uuid::now_v7(), Uuid::now_v7(), true);
        statuses(&router, "/things", &ana, 30).await;
        statuses(&router, "/things", &bruno, 30).await;

        assert_eq!(
            statuses(&router, "/things", &bruno, 1).await,
            [StatusCode::TOO_MANY_REQUESTS]
        );
        assert_eq!(
            statuses(&router, "/things", &other, 1).await,
            [StatusCode::OK]
        );
    }

    #[tokio::test]
    async fn screens_and_the_employee_list_are_not_counted() {
        let router = router();
        let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        let screen = actor(company_id, user_id, false);
        let assistant = actor(company_id, user_id, true);

        let screens = statuses(&router, "/things", &screen, 70).await;
        let employees = statuses(&router, EMPLOYEES_PATH, &assistant, 70).await;
        let calls = statuses(&router, "/things", &assistant, 60).await;

        for statuses in [screens, employees, calls] {
            assert!(statuses.iter().all(|status| *status == StatusCode::OK));
        }
    }

    #[tokio::test]
    async fn writes_and_previews_have_their_own_hourly_budget_per_member_and_per_company() {
        let mut rate_limit = rate_limit();
        rate_limit.member_writes = RateLimiter::shared(2, WRITE_WINDOW);
        rate_limit.company_writes = RateLimiter::shared(3, WRITE_WINDOW);
        let router = Router::new()
            .route("/things", get(|| async { "ok" }).post(|| async { "ok" }))
            .route(auth::CONFIRMATIONS_PATH, post(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(rate_limit, limit));
        let company_id = Uuid::now_v7();
        let ana = actor(company_id, Uuid::now_v7(), true);
        let bruno = actor(company_id, Uuid::now_v7(), true);
        let send = |method: &'static str, path: &'static str, actor: Actor| {
            let router = router.clone();
            async move {
                router
                    .oneshot(
                        Request::builder()
                            .method(method)
                            .uri(path)
                            .extension(actor)
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap()
                    .status()
            }
        };

        let mut ana_writes = Vec::new();
        for _ in 0..3 {
            ana_writes.push(send("POST", "/things", ana.clone()).await);
        }

        assert_eq!(
            ana_writes,
            [
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::TOO_MANY_REQUESTS
            ]
        );
        assert_eq!(send("GET", "/things", ana.clone()).await, StatusCode::OK);
        assert_eq!(
            send("POST", auth::CONFIRMATIONS_PATH, ana.clone()).await,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(
            send("POST", auth::CONFIRMATIONS_PATH, bruno.clone()).await,
            StatusCode::OK
        );
        assert_eq!(
            send("POST", "/things", bruno).await,
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    #[tokio::test]
    async fn a_confirmation_is_looked_up_only_while_the_hourly_budget_has_room() {
        let database = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        database.set_nonblocking(true).unwrap();
        let url = format!("postgres://{}/unused", database.local_addr().unwrap());
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(200))
            .connect_lazy(&url)
            .unwrap();
        let mut rate_limit = AssistantRateLimit::new(pool);
        rate_limit.member_writes = RateLimiter::shared(1, WRITE_WINDOW);
        let router = Router::new()
            .route("/things", post(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(rate_limit, limit));
        let ana = actor(Uuid::now_v7(), Uuid::now_v7(), true);
        let send = || {
            router.clone().oneshot(
                Request::post("/things")
                    .extension(ana.clone())
                    .header(auth::CONFIRMATION_HEADER, "scc_token; item=0; batch=00")
                    .body(Body::empty())
                    .unwrap(),
            )
        };

        assert_eq!(send().await.unwrap().status(), StatusCode::OK);
        assert!(database.accept().is_ok());
        while database.accept().is_ok() {}
        let refused = send().await.unwrap();
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(refused.headers()[RETRY_AFTER], "3600");
        assert!(database.accept().is_err());
    }

    #[tokio::test]
    async fn the_write_budget_follows_the_operation_s_class_not_the_method() {
        use crate::assistant_gate::Scope;
        use crate::assistant_operations::{Class, Delete, Operation, Requirement};

        let mut rate_limit = rate_limit();
        rate_limit.member_writes = RateLimiter::shared(1, WRITE_WINDOW);
        let router = Router::new()
            .route("/things", post(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(rate_limit, limit));
        let ana = actor(Uuid::now_v7(), Uuid::now_v7(), true);
        let send = |class: Class| {
            let (router, ana) = (router.clone(), ana.clone());
            async move {
                let call = AssistantCall {
                    scope: Scope::Full,
                    operation: Arc::new(Operation {
                        id: "x".to_string(),
                        class,
                        delete: Delete::None,
                        takes_body: true,
                        requires: Requirement::Nothing,
                    }),
                    parameters: Default::default(),
                };
                router
                    .oneshot(
                        Request::post("/things")
                            .extension(ana)
                            .extension(call)
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap()
                    .status()
            }
        };

        for _ in 0..3 {
            assert_eq!(send(Class::FullRead).await, StatusCode::OK);
            assert_eq!(send(Class::Internal).await, StatusCode::OK);
        }
        assert_eq!(send(Class::WriteS).await, StatusCode::OK);
        assert_eq!(send(Class::Write).await, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(send(Class::FullRead).await, StatusCode::OK);
    }

    #[test]
    fn refusals_without_a_company_count_sixty_a_minute_per_member() {
        let budget = MinuteBudget::new();
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());

        assert!((0..LIMIT).all(|_| budget.allow(ana)));
        assert!(!budget.allow(ana));
        assert!(budget.allow(bruno));
    }
}
