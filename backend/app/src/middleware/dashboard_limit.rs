use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::Actor;
use shared_kernel::http::error_response;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{Instant, timeout, timeout_at};
use tracing::Instrument;
use uuid::Uuid;

use super::timeout::timed_out;

const MAX_EVALUATIONS: u32 = 4;
const POOL_SHARE: u32 = 4;
const MAX_EVALUATIONS_PER_MEMBER: usize = 2;
const MAX_EVALUATIONS_PER_COMPANY: usize = 2;
const BODY_LIMIT: usize = 36 * 1024;
const SLOT_WAIT: Duration = Duration::from_secs(3);
const EVALUATION_LIMIT: Duration = Duration::from_secs(40);

#[derive(Clone)]
pub struct DashboardLimit {
    server: Arc<Semaphore>,
    members: Slots,
    companies: Slots,
    charts: ChartSlots,
}

#[derive(Clone)]
struct ChartSlots {
    members: Slots,
    companies: Slots,
    server: Arc<Semaphore>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Evaluation {
    Numbers,
    Chart,
}

#[derive(Clone)]
pub(super) struct Slots {
    cap: usize,
    by_key: Arc<Mutex<HashMap<Uuid, Arc<Semaphore>>>>,
}

impl Slots {
    pub(super) fn new(cap: usize) -> Self {
        Self {
            cap,
            by_key: Arc::default(),
        }
    }

    pub(super) fn of(&self, key: Uuid) -> Arc<Semaphore> {
        let mut by_key = self.by_key.lock().unwrap_or_else(PoisonError::into_inner);
        by_key.retain(|_, slots| Arc::strong_count(slots) > 1);
        Arc::clone(
            by_key
                .entry(key)
                .or_insert_with(|| Arc::new(Semaphore::new(self.cap))),
        )
    }
}

/// Takes one slot of each, in this order, waiting at most `wait` in all; or answers the name of
/// the one that was full.
pub(super) async fn take_in_turn(
    wanted: Vec<(&'static str, Arc<Semaphore>)>,
    wait: Duration,
) -> Result<Vec<OwnedSemaphorePermit>, &'static str> {
    let deadline = Instant::now() + wait;
    let mut held = Vec::with_capacity(wanted.len());
    for (cap, slots) in wanted {
        match timeout_at(deadline, slots.acquire_owned()).await {
            Ok(Ok(slot)) => held.push(slot),
            _ => return Err(cap),
        }
    }
    Ok(held)
}

impl DashboardLimit {
    pub fn new(max_connections: u32) -> Self {
        let server = (max_connections / POOL_SHARE).clamp(1, MAX_EVALUATIONS);
        Self {
            server: Arc::new(Semaphore::new(server as usize)),
            members: Slots::new(MAX_EVALUATIONS_PER_MEMBER),
            companies: Slots::new(MAX_EVALUATIONS_PER_COMPANY),
            charts: ChartSlots {
                members: Slots::new(MAX_EVALUATIONS_PER_MEMBER),
                companies: Slots::new(MAX_EVALUATIONS_PER_COMPANY),
                server: Arc::new(Semaphore::new((server / 2).max(1) as usize)),
            },
        }
    }

    async fn enter(
        &self,
        evaluation: Evaluation,
        user_id: Uuid,
        company_id: Uuid,
    ) -> Result<Vec<OwnedSemaphorePermit>, &'static str> {
        let mut wanted = match evaluation {
            Evaluation::Numbers => vec![
                ("member", self.members.of(user_id)),
                ("company", self.companies.of(company_id)),
            ],
            Evaluation::Chart => vec![
                ("chart_member", self.charts.members.of(user_id)),
                ("chart_company", self.charts.companies.of(company_id)),
                ("chart_server", Arc::clone(&self.charts.server)),
            ],
        };
        wanted.push(("server", Arc::clone(&self.server)));
        take_in_turn(wanted, SLOT_WAIT).await
    }
}

pub(super) fn evaluation(method: &Method, path: &str) -> Option<Evaluation> {
    let numbers = match path {
        "/dashboard/charts/preview" => {
            return (method == Method::POST).then_some(Evaluation::Chart);
        }
        "/dashboard" => method == Method::PUT,
        "/dashboard/values" => method == Method::GET || method == Method::HEAD,
        "/dashboard/preview" | "/dashboard/suggestions" => method == Method::POST,
        _ => false,
    };
    numbers.then_some(Evaluation::Numbers)
}

pub async fn limit(
    State(dashboard_limit): State<DashboardLimit>,
    request: Request,
    next: Next,
) -> Response {
    let evaluation = evaluation(request.method(), request.uri().path());
    let member = request
        .extensions()
        .get::<Actor>()
        .and_then(|actor| Some((actor.user_id()?, actor.company_id())));
    let (Some(evaluation), Some((user_id, company_id))) = (evaluation, member) else {
        return next.run(request).await;
    };
    let (parts, body) = request.into_parts();
    let Ok(body) = to_bytes(body, BODY_LIMIT).await else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "Requisição inválida.",
        );
    };
    let request = Request::from_parts(parts, Body::from(body));
    match dashboard_limit.enter(evaluation, user_id, company_id).await {
        Ok(held) => run_to_the_end(held, EVALUATION_LIMIT, request, next).await,
        Err(cap) => {
            tracing::warn!(%company_id, cap, "dashboard busy");
            busy()
        }
    }
}

/// Runs the request in a task of its own, which keeps the slots until it ends, or for `at_most`,
/// also when the request is dropped.
pub(super) async fn run_to_the_end(
    held: Vec<OwnedSemaphorePermit>,
    at_most: Duration,
    request: Request,
    next: Next,
) -> Response {
    let run = async move {
        let answer = timeout(at_most, next.run(request)).await;
        drop(held);
        answer.unwrap_or_else(|_| timed_out(at_most))
    };
    match tokio::spawn(run.in_current_span()).await {
        Ok(response) => response,
        Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
        Err(_) => busy(),
    }
}

fn busy() -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "busy",
        "O dashboard está ocupado. Tente de novo em instantes.",
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::Router;
    use axum::routing::any;
    use serde_json::{Value, json};
    use shared_kernel::value_objects::CompanyKind;
    use sqlx::PgPool;
    use tower::ServiceExt;

    use super::*;
    use crate::adapters::{DashboardCatalogOptions, DashboardEvaluationSources};
    use crate::middleware::tests::logs;

    const EVALUATIONS: [(&str, &str); 4] = [
        ("GET", "/dashboard/values"),
        ("POST", "/dashboard/preview"),
        ("POST", "/dashboard/suggestions"),
        ("PUT", "/dashboard"),
    ];

    const CHART: (&str, &str) = ("POST", "/dashboard/charts/preview");

    struct Server {
        router: Router,
        entered: Arc<Semaphore>,
        release: Arc<Semaphore>,
    }

    impl Server {
        fn new(max_connections: u32) -> Self {
            let entered = Arc::new(Semaphore::new(0));
            let release = Arc::new(Semaphore::new(0));
            let (inside, held) = (entered.clone(), release.clone());
            let router = Router::new()
                .fallback(any(move || async move {
                    inside.add_permits(1);
                    held.acquire().await.unwrap().forget();
                    "ok"
                }))
                .layer(axum::middleware::from_fn_with_state(
                    DashboardLimit::new(max_connections),
                    limit,
                ));
            Self {
                router,
                entered,
                release,
            }
        }

        fn send(
            &self,
            route: (&str, &str),
            member: Uuid,
            company: Uuid,
        ) -> tokio::task::JoinHandle<Response> {
            let actor = Actor::user(None, member, company, true, BTreeSet::new());
            self.send_as(route, actor, Body::empty())
        }

        fn send_as(
            &self,
            (method, path): (&str, &str),
            actor: Actor,
            body: Body,
        ) -> tokio::task::JoinHandle<Response> {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .extension(actor)
                .body(body)
                .unwrap();
            let router = self.router.clone();
            tokio::spawn(async move { router.oneshot(request).await.unwrap() })
        }

        async fn inside(&self, count: u32) {
            self.entered.acquire_many(count).await.unwrap().forget();
        }
    }

    async fn assert_busy(response: Response) {
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            json!({ "error": {
                "code": "busy",
                "message": "O dashboard está ocupado. Tente de novo em instantes."
            } })
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_third_evaluation_of_a_member_waits_3_seconds_and_is_refused() {
        let server = Server::new(20);
        let member = Uuid::now_v7();
        for evaluation in [EVALUATIONS[0], EVALUATIONS[1]] {
            server.send(evaluation, member, Uuid::now_v7());
        }
        server.inside(2).await;

        for evaluation in EVALUATIONS {
            let started = Instant::now();
            let refused = server.send(evaluation, member, Uuid::now_v7());
            assert_busy(refused.await.unwrap()).await;
            assert_eq!(started.elapsed().as_secs(), 3, "{evaluation:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_third_evaluation_of_a_company_is_refused_and_another_company_enters() {
        let server = Server::new(20);
        let company = Uuid::now_v7();
        for _ in 0..2 {
            server.send(EVALUATIONS[0], Uuid::now_v7(), company);
        }
        server.inside(2).await;

        let refused = server.send(EVALUATIONS[3], Uuid::now_v7(), company);
        let other = server.send(EVALUATIONS[0], Uuid::now_v7(), Uuid::now_v7());

        server.inside(1).await;
        assert_busy(refused.await.unwrap()).await;
        server.release.add_permits(3);
        assert_eq!(other.await.unwrap().status(), StatusCode::OK);
    }

    #[tokio::test(start_paused = true)]
    async fn the_server_evaluates_a_quarter_of_the_pool_and_never_more_than_four() {
        for (max_connections, cap) in [(10, 2), (20, 4), (100, 4)] {
            let server = Server::new(max_connections);
            for _ in 0..cap {
                server.send(EVALUATIONS[0], Uuid::now_v7(), Uuid::now_v7());
            }
            server.inside(cap).await;

            let refused = server.send(EVALUATIONS[0], Uuid::now_v7(), Uuid::now_v7());

            assert_busy(refused.await.unwrap()).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_third_chart_of_a_member_or_a_company_is_refused() {
        let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
        for next in [
            |member, _| (member, Uuid::now_v7()),
            |_, company| (Uuid::now_v7(), company),
        ] as [fn(Uuid, Uuid) -> (Uuid, Uuid); 2]
        {
            let server = Server::new(100);
            for _ in 0..2 {
                let (member, company) = next(member, company);
                server.send(CHART, member, company);
            }
            server.inside(2).await;

            let started = Instant::now();
            let (member, company) = next(member, company);
            let refused = server.send(CHART, member, company);
            assert_busy(refused.await.unwrap()).await;
            assert_eq!(started.elapsed().as_secs(), 3);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn charts_never_hold_more_than_half_of_the_server_and_the_numbers_do_not_wait_for_them() {
        for (max_connections, charts, numbers) in [(10, 1, 1), (20, 2, 2), (100, 2, 2)] {
            let server = Server::new(max_connections);
            let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
            for _ in 0..charts {
                server.send(CHART, member, company);
            }
            server.inside(charts).await;
            let waiting = server.send(CHART, Uuid::now_v7(), Uuid::now_v7());
            tokio::time::sleep(Duration::from_secs(1)).await;

            let started = Instant::now();
            for _ in 0..numbers {
                server.send(EVALUATIONS[0], member, company);
            }
            server.inside(numbers).await;

            assert_eq!(started.elapsed(), Duration::ZERO);
            assert_busy(waiting.await.unwrap()).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_waiting_evaluation_enters_when_a_slot_is_freed() {
        let server = Server::new(20);
        let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
        let first = server.send(EVALUATIONS[0], member, company);
        let second = server.send(EVALUATIONS[0], member, company);
        server.inside(2).await;
        let waiting = server.send(EVALUATIONS[0], member, company);
        tokio::time::sleep(Duration::from_secs(1)).await;

        server.release.add_permits(1);
        server.inside(1).await;
        server.release.add_permits(2);

        for evaluation in [first, second, waiting] {
            assert_eq!(evaluation.await.unwrap().status(), StatusCode::OK);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_abandoned_evaluation_keeps_its_slots_until_it_ends() {
        let server = Server::new(20);
        let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
        for evaluation in [0, 1].map(|_| server.send(EVALUATIONS[0], member, company)) {
            server.inside(1).await;
            evaluation.abort();
            assert!(evaluation.await.is_err());
        }

        let refused = server.send(EVALUATIONS[0], member, company);
        assert_busy(refused.await.unwrap()).await;
        server.release.add_permits(3);
        let next = server.send(EVALUATIONS[0], member, company);

        assert_eq!(next.await.unwrap().status(), StatusCode::OK);
    }

    #[tokio::test(start_paused = true)]
    async fn an_evaluation_that_never_ends_frees_its_slots_after_40_seconds() {
        let server = Server::new(20);
        let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
        let started = Instant::now();
        let abandoned = server.send(EVALUATIONS[0], member, company);
        let waiting = server.send(EVALUATIONS[3], member, company);
        server.inside(2).await;
        abandoned.abort();

        tokio::time::sleep(Duration::from_secs(36)).await;
        let refused = server.send(EVALUATIONS[0], member, company);
        assert_busy(refused.await.unwrap()).await;
        server.send(EVALUATIONS[0], member, company);
        server.send(EVALUATIONS[0], member, company);
        server.inside(2).await;

        assert_eq!(started.elapsed().as_secs(), 40);
        let response = waiting.await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["error"]["code"], "timeout");
    }

    #[sqlx::test]
    async fn the_slot_of_an_abandoned_request_is_free_only_after_its_statement_ends(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        dashboard::migrate(&pool).await.unwrap();
        let router = dashboard::router(
            pool.clone(),
            Arc::new(DashboardEvaluationSources::new(pool.clone())),
            Arc::new(DashboardCatalogOptions::new(pool.clone())),
        )
        .layer(axum::middleware::from_fn_with_state(
            DashboardLimit::new(4),
            limit,
        ));
        let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
        let send = |method: &str, path: &str, body: Value| {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .extension(Actor::user(None, member, company, true, BTreeSet::new()))
                .extension(CompanyKind::GrainMerchant)
                .body(Body::from(body.to_string()))
                .unwrap();
            tokio::spawn(router.clone().oneshot(request))
        };
        let card = json!({
            "id": Uuid::now_v7(), "kind": "number", "title": "Saldo", "width": 1,
            "format": "auto", "formula": { "metric": "finance.account_balance", "params": {} }
        });
        let layout = json!({ "version": 0, "cards": [card] });
        let saved = send("PUT", "/dashboard", layout).await.unwrap().unwrap();
        assert_eq!(saved.status(), StatusCode::OK);
        let mut lock = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE finance.accounts IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *lock)
            .await
            .unwrap();
        let abandoned = send("GET", "/dashboard/values", Value::Null);
        for _ in 0..200 {
            if blocked(&pool).await == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(blocked(&pool).await, 1);

        abandoned.abort();
        assert!(abandoned.await.is_err());
        let refused = send("GET", "/dashboard/values", Value::Null);

        assert_busy(refused.await.unwrap().unwrap()).await;
        assert_eq!(blocked(&pool).await, 1);
        lock.rollback().await.unwrap();
        let next = send("GET", "/dashboard/values", Value::Null);
        assert_eq!(next.await.unwrap().unwrap().status(), StatusCode::OK);
    }

    async fn blocked(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_that_never_ends_takes_no_slot() {
        let server = Server::new(20);
        let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
        let actor = || Actor::user(None, member, company, true, BTreeSet::new());
        for _ in 0..2 {
            let endless =
                futures_util::stream::pending::<Result<bytes::Bytes, std::convert::Infallible>>();
            server.send_as(EVALUATIONS[1], actor(), Body::from_stream(endless));
        }
        tokio::time::sleep(Duration::from_secs(1)).await;

        let started = Instant::now();
        server.send(EVALUATIONS[1], member, company);
        server.inside(1).await;

        assert_eq!(started.elapsed(), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_above_36_kb_is_a_bad_request_and_the_largest_one_arrives_whole() {
        let router = Router::new()
            .fallback(any(
                |body: bytes::Bytes| async move { body.len().to_string() },
            ))
            .layer(axum::middleware::from_fn_with_state(
                DashboardLimit::new(20),
                limit,
            ));
        for (size, status, answer) in [
            (36 * 1024, StatusCode::OK, "36864"),
            (
                36 * 1024 + 1,
                StatusCode::BAD_REQUEST,
                r#"{"error":{"code":"bad_request","message":"Requisição inválida."}}"#,
            ),
        ] {
            let actor = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());
            let request = Request::builder()
                .method("PUT")
                .uri("/dashboard")
                .extension(actor)
                .body(Body::from(vec![b' '; size]))
                .unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), status);
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert_eq!(String::from_utf8(bytes.to_vec()).unwrap(), answer);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_integration_key_takes_no_slot() {
        let server = Server::new(20);
        let company = Uuid::now_v7();
        for _ in 0..5 {
            let key = Actor::integration(None, Uuid::now_v7(), company, BTreeSet::new());
            server.send_as(EVALUATIONS[0], key, Body::empty());
        }
        let started = Instant::now();
        server.inside(5).await;

        server.send(EVALUATIONS[0], Uuid::now_v7(), company);
        server.inside(1).await;

        assert_eq!(started.elapsed(), Duration::ZERO);
    }

    #[tokio::test]
    async fn a_panic_of_an_evaluation_reaches_the_layers_outside() {
        let router = Router::new()
            .fallback(any(|| async { panic!("evaluation") as &'static str }))
            .layer(axum::middleware::from_fn_with_state(
                DashboardLimit::new(20),
                limit,
            ))
            .layer(crate::middleware::catch_panic::layer());
        let actor = Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), true, BTreeSet::new());
        let request = Request::builder()
            .uri("/dashboard/values")
            .extension(actor)
            .body(Body::empty())
            .unwrap();

        let response = router.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("evaluation"));
    }

    #[tokio::test(start_paused = true)]
    async fn the_routes_that_read_no_source_never_wait() {
        let server = Server::new(20);
        let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
        for _ in 0..2 {
            server.send(EVALUATIONS[0], member, company);
        }
        server.inside(2).await;

        for free in [
            ("GET", "/dashboard"),
            ("DELETE", "/dashboard"),
            ("GET", "/dashboard/catalog"),
            ("GET", "/titles"),
        ] {
            server.send(free, member, company);
        }

        let started = Instant::now();
        server.inside(4).await;
        assert_eq!(started.elapsed(), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn each_refusal_warns_with_the_company_and_the_cap_that_was_hit() {
        let captured = logs::Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let server = Server::new(10);
        let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
        for _ in 0..2 {
            server.send(EVALUATIONS[0], member, company);
        }
        server.inside(2).await;

        for (cap, member, company) in [
            ("member", member, Uuid::now_v7()),
            ("company", Uuid::now_v7(), company),
            ("server", Uuid::now_v7(), Uuid::now_v7()),
        ] {
            let mut lines = Vec::new();
            for _ in 0..5 {
                tracing::callsite::rebuild_interest_cache();
                let refused = server.send(EVALUATIONS[0], member, company);
                assert_busy(refused.await.unwrap()).await;
                lines = captured
                    .text()
                    .lines()
                    .filter(|line| line.contains(&company.to_string()) && line.contains(cap))
                    .map(str::to_string)
                    .collect();
                if !lines.is_empty() {
                    break;
                }
            }
            assert_eq!(lines.len(), 1, "{cap} {}", captured.text());
            assert!(lines[0].contains("WARN"), "{}", lines[0]);
            assert!(lines[0].contains("dashboard busy"), "{}", lines[0]);
        }
    }

    #[tokio::test]
    async fn the_counts_of_members_and_companies_at_rest_are_forgotten() {
        let limit = DashboardLimit::new(20);
        for _ in 0..50 {
            for evaluation in [Evaluation::Numbers, Evaluation::Chart] {
                let held = limit
                    .enter(evaluation, Uuid::now_v7(), Uuid::now_v7())
                    .await;
                drop(held.unwrap());
            }
        }
        assert_eq!(limit.members.by_key.lock().unwrap().len(), 1);
        assert_eq!(limit.companies.by_key.lock().unwrap().len(), 1);
    }
}
