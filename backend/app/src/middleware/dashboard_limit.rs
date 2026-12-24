use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::Actor;
use shared_kernel::http::error_response;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{Instant, timeout_at};
use uuid::Uuid;

const MAX_EVALUATIONS: u32 = 4;
const POOL_SHARE: u32 = 4;
const MAX_EVALUATIONS_PER_MEMBER: usize = 2;
const MAX_EVALUATIONS_PER_COMPANY: usize = 2;
const SLOT_WAIT: Duration = Duration::from_secs(3);

#[derive(Clone)]
pub struct DashboardLimit {
    server: Arc<Semaphore>,
    members: Slots,
    companies: Slots,
}

#[derive(Clone)]
struct Slots {
    cap: usize,
    by_key: Arc<Mutex<HashMap<Uuid, Arc<Semaphore>>>>,
}

impl Slots {
    fn new(cap: usize) -> Self {
        Self {
            cap,
            by_key: Arc::default(),
        }
    }

    fn of(&self, key: Uuid) -> Arc<Semaphore> {
        let mut by_key = self.by_key.lock().unwrap_or_else(PoisonError::into_inner);
        by_key.retain(|_, slots| Arc::strong_count(slots) > 1);
        Arc::clone(
            by_key
                .entry(key)
                .or_insert_with(|| Arc::new(Semaphore::new(self.cap))),
        )
    }
}

impl DashboardLimit {
    pub fn new(max_connections: u32) -> Self {
        let server = (max_connections / POOL_SHARE).clamp(1, MAX_EVALUATIONS);
        Self {
            server: Arc::new(Semaphore::new(server as usize)),
            members: Slots::new(MAX_EVALUATIONS_PER_MEMBER),
            companies: Slots::new(MAX_EVALUATIONS_PER_COMPANY),
        }
    }

    async fn enter(&self, actor: &Actor) -> Result<Vec<OwnedSemaphorePermit>, &'static str> {
        let deadline = Instant::now() + SLOT_WAIT;
        let mut wanted = Vec::new();
        if let Some(member) = actor.user_id() {
            wanted.push(("member", self.members.of(member)));
        }
        wanted.push(("company", self.companies.of(actor.company_id())));
        wanted.push(("server", Arc::clone(&self.server)));

        let mut held = Vec::with_capacity(wanted.len());
        for (cap, slots) in wanted {
            match timeout_at(deadline, slots.acquire_owned()).await {
                Ok(Ok(slot)) => held.push(slot),
                _ => return Err(cap),
            }
        }
        Ok(held)
    }
}

fn evaluates(method: &Method, path: &str) -> bool {
    match path {
        "/dashboard" => method == Method::PUT,
        "/dashboard/values" => method == Method::GET || method == Method::HEAD,
        "/dashboard/preview" | "/dashboard/suggestions" => method == Method::POST,
        _ => false,
    }
}

pub async fn limit(
    State(dashboard_limit): State<DashboardLimit>,
    request: Request,
    next: Next,
) -> Response {
    let actor = match request.extensions().get::<Actor>() {
        Some(actor) if evaluates(request.method(), request.uri().path()) => actor.clone(),
        _ => return next.run(request).await,
    };
    match dashboard_limit.enter(&actor).await {
        Ok(_held) => next.run(request).await,
        Err(cap) => {
            tracing::warn!(company_id = %actor.company_id(), cap, "dashboard busy");
            error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "busy",
                "O painel está ocupado. Tente de novo em instantes.",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::routing::any;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::middleware::tests::logs;

    const EVALUATIONS: [(&str, &str); 4] = [
        ("GET", "/dashboard/values"),
        ("POST", "/dashboard/preview"),
        ("POST", "/dashboard/suggestions"),
        ("PUT", "/dashboard"),
    ];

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
            (method, path): (&str, &str),
            member: Uuid,
            company: Uuid,
        ) -> tokio::task::JoinHandle<Response> {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .extension(Actor::user(None, member, company, true, BTreeSet::new()))
                .body(Body::empty())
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
                "message": "O painel está ocupado. Tente de novo em instantes."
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
    async fn an_evaluation_canceled_midway_frees_its_slots() {
        let server = Server::new(20);
        let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
        for _ in 0..3 {
            let evaluations = [0, 1].map(|_| server.send(EVALUATIONS[0], member, company));
            server.inside(2).await;
            for evaluation in evaluations {
                evaluation.abort();
                assert!(evaluation.await.is_err());
            }
        }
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
            let (member, company) = (Uuid::now_v7(), Uuid::now_v7());
            let actor = Actor::user(None, member, company, true, BTreeSet::new());
            drop(limit.enter(&actor).await.unwrap());
        }
        assert_eq!(limit.members.by_key.lock().unwrap().len(), 1);
        assert_eq!(limit.companies.by_key.lock().unwrap().len(), 1);
    }
}
