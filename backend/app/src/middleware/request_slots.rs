use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::http::error_response;

use super::dashboard_limit::{Slots, evaluation, run_to_the_end, take_in_turn};
use super::timeout::{calls_sefaz, confirms_code, is_upload};
use super::upload_limit::{caller_id, company_id};

/// The connections that the dispatchers and the routines may hold at once (see Layers in
/// `app/docs/middleware.md`).
const HELD_BY_THE_SYSTEM: u32 = 7;
const TURN_WAIT: Duration = Duration::from_secs(10);
const READ_LIMIT: Duration = Duration::from_secs(5 * 60);

#[derive(Clone)]
pub struct RequestSlots {
    callers: Slots,
    companies: Slots,
}

impl RequestSlots {
    /// A company runs three fifths of the pool, or what the system leaves of it but one connection
    /// for the others, and never fewer than 6; a person or a key, two thirds of a company: 12 and 8
    /// of 20, 6 and 4 of 10.
    pub fn new(max_connections: u32) -> Self {
        let left = max_connections.saturating_sub(HELD_BY_THE_SYSTEM + 1);
        let company = (max_connections / 5 * 3).min(left).max(6) as usize;
        Self {
            callers: Slots::new((company * 2).div_ceil(3)),
            companies: Slots::new(company),
        }
    }
}

fn has_a_cap_of_its_own(method: &Method, path: &str) -> bool {
    is_upload(method, path)
        || calls_sefaz(method, path)
        || confirms_code(method, path)
        || evaluation(method, path).is_some()
}

pub async fn limit(
    State(request_slots): State<RequestSlots>,
    request: Request,
    next: Next,
) -> Response {
    let caller = caller_id(&request)
        .filter(|_| !has_a_cap_of_its_own(request.method(), request.uri().path()));
    let Some(caller) = caller else {
        return next.run(request).await;
    };
    let company = company_id(&request);
    let mut wanted = vec![("caller", request_slots.callers.of(caller))];
    wanted.extend(company.map(|company| ("company", request_slots.companies.of(company))));
    match take_in_turn(wanted, TURN_WAIT).await {
        Ok(held) if request.method().is_safe() => {
            run_to_the_end(held, READ_LIMIT, request, next).await
        }
        Ok(_held) => next.run(request).await,
        Err(cap) => {
            tracing::warn!(
                company_id = company.map(tracing::field::display),
                cap,
                "too many requests at once"
            );
            error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "busy",
                "O sistema está ocupado. Tente de novo em instantes.",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::routing::any;
    use serde_json::{Value, json};
    use shared_kernel::Actor;
    use tokio::sync::Semaphore;
    use tokio::task::JoinHandle;
    use tokio::time::Instant;
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::middleware::tests::logs;

    const READ: (&str, &str) = ("GET", "/titles");
    const WRITE: (&str, &str) = ("POST", "/titles");

    struct Server {
        router: Router,
        entered: Arc<Semaphore>,
        release: Arc<Semaphore>,
        ended: Arc<AtomicUsize>,
    }

    impl Server {
        fn new(max_connections: u32) -> Self {
            let entered = Arc::new(Semaphore::new(0));
            let release = Arc::new(Semaphore::new(0));
            let ended = Arc::new(AtomicUsize::new(0));
            let (inside, held, done) = (entered.clone(), release.clone(), ended.clone());
            let router = Router::new()
                .fallback(any(move || async move {
                    inside.add_permits(1);
                    held.acquire().await.unwrap().forget();
                    done.fetch_add(1, Ordering::SeqCst);
                    "ok"
                }))
                .layer(axum::middleware::from_fn_with_state(
                    RequestSlots::new(max_connections),
                    limit,
                ));
            Self {
                router,
                entered,
                release,
                ended,
            }
        }

        fn send(
            &self,
            (method, path): (&str, &str),
            actor: Option<&Actor>,
        ) -> JoinHandle<Response> {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap();
            if let Some(actor) = actor {
                request.extensions_mut().insert(actor.caller().clone());
                request.extensions_mut().insert(actor.clone());
            }
            let router = self.router.clone();
            tokio::spawn(async move { router.oneshot(request).await.unwrap() })
        }

        async fn inside(&self, count: u32) {
            self.entered.acquire_many(count).await.unwrap().forget();
        }
    }

    fn member(person: Uuid, company: Uuid) -> Actor {
        Actor::user(None, person, company, true, BTreeSet::new())
    }

    async fn assert_busy(response: Response) {
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            json!({ "error": {
                "code": "busy",
                "message": "O sistema está ocupado. Tente de novo em instantes."
            } })
        );
    }

    #[test]
    fn the_counts_follow_the_pool_and_are_never_below_four_and_six() {
        for (max_connections, caller, company) in
            [(10, 4, 6), (15, 5, 7), (20, 8, 12), (40, 16, 24)]
        {
            let slots = RequestSlots::new(max_connections);
            let counts = [&slots.callers, &slots.companies]
                .map(|slots| slots.of(Uuid::now_v7()).available_permits());
            assert_eq!(counts, [caller, company], "{max_connections}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_ninth_request_of_a_person_in_any_company_waits_for_one_to_end() {
        let server = Server::new(20);
        let person = Uuid::now_v7();
        for _ in 0..8 {
            server.send(READ, Some(&member(person, Uuid::now_v7())));
        }
        server.inside(8).await;

        let ninth = server.send(WRITE, Some(&member(person, Uuid::now_v7())));
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(server.entered.available_permits(), 0);
        server.release.add_permits(1);
        server.inside(1).await;
        server.release.add_permits(8);

        assert_eq!(ninth.await.unwrap().status(), StatusCode::OK);
    }

    #[tokio::test(start_paused = true)]
    async fn twelve_people_of_a_company_enter_and_the_next_waits_while_another_company_passes() {
        let server = Server::new(20);
        let company = Uuid::now_v7();
        for _ in 0..12 {
            server.send(READ, Some(&member(Uuid::now_v7(), company)));
        }
        server.inside(12).await;

        let refused = server.send(READ, Some(&member(Uuid::now_v7(), company)));
        let other = server.send(READ, Some(&member(Uuid::now_v7(), Uuid::now_v7())));
        server.inside(1).await;

        assert_busy(refused.await.unwrap()).await;
        server.release.add_permits(13);
        assert_eq!(other.await.unwrap().status(), StatusCode::OK);
    }

    #[tokio::test(start_paused = true)]
    async fn the_assistant_counts_with_its_member_and_a_key_by_itself() {
        let server = Server::new(20);
        let (person, company) = (Uuid::now_v7(), Uuid::now_v7());
        let screen = member(person, company);
        let assistant = member(person, company).with_assistant_connection(Uuid::now_v7());
        for actor in [&screen, &assistant].repeat(4) {
            server.send(READ, Some(actor));
        }
        server.inside(8).await;

        let ninth = server.send(READ, Some(&assistant));
        let key = Actor::integration(None, Uuid::now_v7(), company, BTreeSet::new());
        server.send(READ, Some(&key));
        server.inside(1).await;

        assert_busy(ninth.await.unwrap()).await;
    }

    #[tokio::test(start_paused = true)]
    async fn an_abandoned_read_keeps_its_slot_until_it_ends_and_an_abandoned_write_frees_it() {
        for (route, entered, ended) in [(READ, 0, 5), (WRITE, 1, 1)] {
            let server = Server::new(10);
            let person = member(Uuid::now_v7(), Uuid::now_v7());
            for _ in 0..4 {
                let request = server.send(route, Some(&person));
                server.inside(1).await;
                request.abort();
                assert!(request.await.is_err());
            }

            let next = server.send(route, Some(&person));
            tokio::time::sleep(Duration::from_secs(5)).await;
            assert_eq!(server.entered.available_permits(), entered, "{route:?}");
            server.release.add_permits(5);

            assert_eq!(next.await.unwrap().status(), StatusCode::OK);
            assert_eq!(server.ended.load(Ordering::SeqCst), ended, "{route:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_read_that_never_ends_frees_its_slot_after_five_minutes() {
        let server = Server::new(10);
        let person = member(Uuid::now_v7(), Uuid::now_v7());
        let started = Instant::now();
        for _ in 0..4 {
            server.send(READ, Some(&person));
        }
        server.inside(4).await;

        tokio::time::sleep(Duration::from_secs(295)).await;
        server.send(READ, Some(&person));
        server.inside(1).await;

        assert_eq!(started.elapsed().as_secs(), 300);
    }

    #[tokio::test(start_paused = true)]
    async fn what_has_a_cap_of_its_own_and_who_has_no_account_take_no_slot() {
        let server = Server::new(10);
        let person = member(Uuid::now_v7(), Uuid::now_v7());
        for _ in 0..4 {
            server.send(READ, Some(&person));
        }
        server.inside(4).await;

        let started = Instant::now();
        for route in [
            ("POST", "/invoices"),
            ("POST", "/observations/1/attachments"),
            ("PUT", "/uploads/1/parts/1"),
            ("POST", "/invoices/issue"),
            ("POST", "/auth/sessions"),
            ("POST", "/auth/contact-changes"),
            ("POST", "/auth/company-purge-confirmations"),
            ("GET", "/dashboard/values"),
            ("POST", "/dashboard/charts/preview"),
        ] {
            server.send(route, Some(&person));
        }
        for _ in 0..20 {
            server.send(READ, None);
        }
        server.inside(29).await;

        assert_eq!(started.elapsed(), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn a_refusal_comes_after_ten_seconds_with_one_warning_of_the_company_and_the_cap() {
        let captured = logs::Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let server = Server::new(10);
        let (person, company) = (Uuid::now_v7(), Uuid::now_v7());
        for person in [person; 4].into_iter().chain([Uuid::now_v7(); 2]) {
            server.send(READ, Some(&member(person, company)));
        }
        server.inside(6).await;

        for (cap, person, company) in [
            ("caller", person, Uuid::now_v7()),
            ("company", Uuid::now_v7(), company),
        ] {
            let mut lines = Vec::new();
            for _ in 0..5 {
                tracing::callsite::rebuild_interest_cache();
                let started = Instant::now();
                let refused = server.send(WRITE, Some(&member(person, company)));
                assert_busy(refused.await.unwrap()).await;
                assert_eq!(started.elapsed().as_secs(), 10);
                lines = captured
                    .text()
                    .lines()
                    .filter(|line| line.contains(&company.to_string()))
                    .map(str::to_string)
                    .collect();
                if !lines.is_empty() {
                    break;
                }
            }
            assert_eq!(lines.len(), 1, "{cap} {}", captured.text());
            let cap = format!("cap=\"{cap}\"");
            for part in ["WARN", "too many requests at once", &cap] {
                assert!(lines[0].contains(part), "{part}: {}", lines[0]);
            }
        }
    }
}
