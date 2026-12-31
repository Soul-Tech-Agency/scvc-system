use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::http::error_response;
use shared_kernel::{Actor, Caller, CallerKind};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

use crate::middleware::rate_limit::RateLimiter;
use crate::middleware::timeout::{BodyWait, is_file_upload, is_media_upload, is_part_upload};
use crate::middleware::upload_meter::UploadMeter;
use crate::middleware::user_rate_limit::too_many;

const MAX_UPLOADS: usize = 8;
const MAX_UPLOADS_PER_CALLER: usize = 2;
const MAX_UPLOADS_PER_COMPANY: usize = 4;
const MAX_MEDIA_UPLOADS: usize = 16;
const MAX_MEDIA_UPLOADS_PER_COMPANY: usize = 6;
const MAX_PARTS: usize = 32;
const MAX_PARTS_PER_CALLER: usize = 4;
const MAX_PARTS_PER_COMPANY: usize = 8;
const WAIT_UNIT: Duration = Duration::from_secs(1);
const WAIT_UNITS: usize = 300;
const WAIT_WINDOW: Duration = Duration::from_secs(10 * 60);

type Held = Arc<Mutex<HashMap<Uuid, usize>>>;

#[derive(Clone)]
pub struct UploadLimit {
    applies: fn(&Method, &str) -> bool,
    slots: Arc<Semaphore>,
    per_caller: usize,
    by_caller: Held,
    per_company: usize,
    by_company: Held,
    meter: Option<&'static UploadMeter>,
    waiting: Option<Arc<RateLimiter<Uuid>>>,
}

struct HeldSlot {
    key: Uuid,
    held: Held,
}

struct Slots {
    _caller: Option<HeldSlot>,
    _company: Option<HeldSlot>,
    _server: OwnedSemaphorePermit,
}

/// Charges the caller, when the request ends or is dropped, for the time its body kept the slot
/// waiting.
struct Charge<'a> {
    budget: &'a RateLimiter<Uuid>,
    caller: Uuid,
    wait: BodyWait,
}

impl Drop for Charge<'_> {
    fn drop(&mut self) {
        let now = Instant::now();
        for _ in 0..self.wait.lag().as_secs() / WAIT_UNIT.as_secs() {
            self.budget.allow(self.caller, now);
        }
    }
}

impl Drop for HeldSlot {
    fn drop(&mut self) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(uploads) = held.get_mut(&self.key) {
            *uploads = uploads.saturating_sub(1);
            if *uploads == 0 {
                held.remove(&self.key);
            }
        }
    }
}

fn take(held: &Held, cap: usize, key: Uuid) -> Option<HeldSlot> {
    let mut by_key = held.lock().unwrap_or_else(PoisonError::into_inner);
    let uploads = by_key.entry(key).or_insert(0);
    if *uploads >= cap {
        return None;
    }
    *uploads += 1;
    Some(HeldSlot {
        key,
        held: Arc::clone(held),
    })
}

impl UploadLimit {
    pub fn new() -> Self {
        Self::with_slots(MAX_UPLOADS)
    }

    pub fn media() -> Self {
        Self::of(
            is_media_upload,
            MAX_MEDIA_UPLOADS,
            MAX_UPLOADS_PER_CALLER,
            MAX_MEDIA_UPLOADS_PER_COMPANY,
        )
    }

    /// The parts of the files sent in parts (ADR 0029 D6).
    pub fn parts(meter: &'static UploadMeter) -> Self {
        Self {
            meter: Some(meter),
            ..Self::of(
                is_part_upload,
                MAX_PARTS,
                MAX_PARTS_PER_CALLER,
                MAX_PARTS_PER_COMPANY,
            )
        }
    }

    fn with_slots(slots: usize) -> Self {
        Self {
            waiting: Some(RateLimiter::shared(WAIT_UNITS, WAIT_WINDOW)),
            ..Self::of(
                is_file_upload,
                slots,
                MAX_UPLOADS_PER_CALLER,
                MAX_UPLOADS_PER_COMPANY,
            )
        }
    }

    fn of(
        applies: fn(&Method, &str) -> bool,
        slots: usize,
        per_caller: usize,
        per_company: usize,
    ) -> Self {
        Self {
            applies,
            slots: Arc::new(Semaphore::new(slots)),
            per_caller,
            by_caller: Arc::new(Mutex::new(HashMap::new())),
            per_company,
            by_company: Arc::new(Mutex::new(HashMap::new())),
            meter: None,
            waiting: None,
        }
    }

    /// The request's slots, or `None` when one of the counts is full.
    fn enter(&self, request: &Request) -> Option<Slots> {
        let caller = match caller_id(request) {
            Some(caller) => Some(take(&self.by_caller, self.per_caller, caller)?),
            None => None,
        };
        let company = match company_id(request) {
            Some(company) => Some(take(&self.by_company, self.per_company, company)?),
            None => None,
        };
        let server = Arc::clone(&self.slots).try_acquire_owned().ok()?;
        Some(Slots {
            _caller: caller,
            _company: company,
            _server: server,
        })
    }
}

pub(super) fn caller_id(request: &Request) -> Option<Uuid> {
    match request.extensions().get::<Caller>().map(Caller::kind) {
        Some(CallerKind::User(id) | CallerKind::Integration(id)) => Some(*id),
        _ => None,
    }
}

pub(super) fn company_id(request: &Request) -> Option<Uuid> {
    request.extensions().get::<Actor>().map(Actor::company_id)
}

fn busy() -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "busy",
        "Muitos arquivos sendo enviados agora. Tente novamente em instantes.",
    )
}

pub async fn limit(
    State(upload_limit): State<UploadLimit>,
    request: Request,
    next: Next,
) -> Response {
    if !(upload_limit.applies)(request.method(), request.uri().path()) {
        return next.run(request).await;
    }

    let budget = upload_limit
        .waiting
        .as_deref()
        .and_then(|budget| Some((budget, caller_id(&request)?)));
    if budget.is_some_and(|(budget, caller)| !budget.has_room(&caller, Instant::now())) {
        return too_many(WAIT_WINDOW.as_secs());
    }

    let Some(_slots) = upload_limit.enter(&request) else {
        if let Some(meter) = upload_limit.meter {
            meter.refused();
        }
        return busy();
    };
    let _in_flight = upload_limit.meter.map(UploadMeter::enter);
    let _charge = budget.and_then(|(budget, caller)| {
        Some(Charge {
            budget,
            caller,
            wait: request.extensions().get::<BodyWait>()?.clone(),
        })
    });
    let response = next.run(request).await;
    if let Some(meter) = upload_limit.meter
        && response.status().is_success()
    {
        meter.received();
    }
    response
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::Method;
    use axum::routing::post;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;

    fn router(upload_limit: UploadLimit, release: Arc<Semaphore>) -> Router {
        let held = move || {
            let release = Arc::clone(&release);
            async move {
                release.acquire().await.unwrap().forget();
                "ok"
            }
        };
        Router::new()
            .route("/invoices", post(held.clone()))
            .route("/fiscal-profile/certificate", post(held))
            .route("/partners", post(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(upload_limit, limit))
    }

    fn post_to(path: &str) -> Request {
        Request::builder()
            .method(Method::POST)
            .uri(path)
            .body(Body::empty())
            .unwrap()
    }

    async fn wait_until_taken(upload_limit: &UploadLimit, taken: usize, total: usize) {
        for _ in 0..2000 {
            if total - upload_limit.slots.available_permits() == taken {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the uploads never took their slots");
    }

    #[tokio::test]
    async fn the_uploads_beyond_the_limit_answer_503_busy_and_others_pass() {
        let upload_limit = UploadLimit::with_slots(2);
        let release = Arc::new(Semaphore::new(0));
        let router = router(upload_limit.clone(), Arc::clone(&release));
        let first = tokio::spawn(router.clone().oneshot(post_to("/invoices")));
        let second = tokio::spawn(
            router
                .clone()
                .oneshot(post_to("/fiscal-profile/certificate")),
        );
        wait_until_taken(&upload_limit, 2, 2).await;

        let busy = router.clone().oneshot(post_to("/invoices")).await.unwrap();
        let other = router.clone().oneshot(post_to("/partners")).await.unwrap();

        assert_eq!(busy.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = to_bytes(busy.into_body(), usize::MAX).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            json!({ "error": {
                "code": "busy",
                "message": "Muitos arquivos sendo enviados agora. Tente novamente em instantes."
            } })
        );
        assert_eq!(other.status(), StatusCode::OK);
        release.add_permits(2);
        assert_eq!(first.await.unwrap().unwrap().status(), StatusCode::OK);
        assert_eq!(second.await.unwrap().unwrap().status(), StatusCode::OK);
    }

    #[test]
    fn the_parts_count_on_their_own_with_32_at_once_4_per_caller_and_8_per_company() {
        let parts = UploadLimit::parts(&crate::middleware::upload_meter::METER);
        let part = "/uploads/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/parts/1";

        assert_eq!(parts.slots.available_permits(), 32);
        assert_eq!((parts.per_caller, parts.per_company), (4, 8));
        assert!((parts.applies)(&Method::PUT, part));
        for (method, path) in [
            (Method::GET, part),
            (Method::POST, "/uploads"),
            (Method::POST, "/documents"),
        ] {
            assert!(!(parts.applies)(&method, path), "{method} {path}");
        }
        for other in [UploadLimit::new(), UploadLimit::media()] {
            assert!(!(other.applies)(&Method::PUT, part));
        }
    }

    #[tokio::test]
    async fn the_parts_beyond_a_count_answer_busy_without_reading_the_body_and_are_measured() {
        use std::collections::BTreeSet;
        use std::sync::atomic::{AtomicBool, Ordering};

        let meter: &'static UploadMeter = Box::leak(Box::new(UploadMeter::new()));
        let parts = UploadLimit::parts(meter);
        let release = Arc::new(Semaphore::new(0));
        let held = {
            let release = Arc::clone(&release);
            move |_body: axum::body::Bytes| {
                let release = Arc::clone(&release);
                async move {
                    release.acquire().await.unwrap().forget();
                    "ok"
                }
            }
        };
        let router = Router::new()
            .route("/uploads/{id}/parts/{n}", axum::routing::put(held))
            .layer(axum::middleware::from_fn_with_state(parts.clone(), limit));
        let part = |user: Uuid, company: Uuid, body: Body| {
            let actor = Actor::user(None, user, company, true, BTreeSet::new());
            let request = Request::builder()
                .method(Method::PUT)
                .uri("/uploads/one/parts/1")
                .extension(actor.caller().clone())
                .extension(actor)
                .body(body)
                .unwrap();
            router.clone().oneshot(request)
        };
        let company = Uuid::now_v7();
        let users = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        let mut running = Vec::new();
        for user in [users[0], users[1]] {
            for _ in 0..4 {
                running.push(tokio::spawn(part(user, company, Body::empty())));
            }
        }
        wait_until_taken(&parts, 8, 32).await;

        let read = Arc::new(AtomicBool::new(false));
        for (user, company) in [(users[0], Uuid::now_v7()), (users[2], company)] {
            let read = Arc::clone(&read);
            let body = Body::from_stream(futures_util::stream::once(async move {
                read.store(true, Ordering::SeqCst);
                Ok::<_, std::io::Error>("part")
            }));
            let busy = part(user, company, body).await.unwrap();
            assert_eq!(busy.status(), StatusCode::SERVICE_UNAVAILABLE);
        }
        assert!(!read.load(Ordering::SeqCst));

        release.add_permits(8);
        for request in running {
            assert_eq!(request.await.unwrap().unwrap().status(), StatusCode::OK);
        }
        assert_eq!(parts.slots.available_permits(), 32);
        let window = meter.take_window(Duration::ZERO);
        assert_eq!((window.peak, window.busy, window.parts), (8, 2, 8));
        assert_eq!(meter.take_window(Duration::ZERO).peak, 0);
    }

    #[tokio::test]
    async fn a_finished_upload_frees_its_slot() {
        let upload_limit = UploadLimit::with_slots(1);
        let release = Arc::new(Semaphore::new(0));
        let router = router(upload_limit.clone(), Arc::clone(&release));
        let first = tokio::spawn(router.clone().oneshot(post_to("/invoices")));
        wait_until_taken(&upload_limit, 1, 1).await;
        release.add_permits(1);
        first.await.unwrap().unwrap();

        let next = tokio::spawn(router.clone().oneshot(post_to("/invoices")));
        wait_until_taken(&upload_limit, 1, 1).await;
        release.add_permits(1);

        assert_eq!(next.await.unwrap().unwrap().status(), StatusCode::OK);
    }

    mod waiting {
        use std::sync::atomic::{AtomicBool, Ordering};

        use axum::http::header::RETRY_AFTER;
        use futures_util::{StreamExt, stream};

        use super::*;
        use crate::middleware::timeout::{self, Timeouts};

        const STATEMENT: &str = "/accounts/1/statements/2026-07";
        const LATE: Duration = Duration::from_secs(29);

        async fn read(body: Body) -> StatusCode {
            match to_bytes(body, usize::MAX).await {
                Ok(bytes) if bytes.is_empty() => StatusCode::FORBIDDEN,
                Ok(_) => StatusCode::CREATED,
                Err(_) => StatusCode::BAD_REQUEST,
            }
        }

        async fn read_with_its_own_pace(body: Body) -> StatusCode {
            tokio::time::timeout(Duration::from_secs(20), read(body))
                .await
                .unwrap_or(StatusCode::SERVICE_UNAVAILABLE)
        }

        async fn read_then_work(body: Body) -> StatusCode {
            let status = read(body).await;
            tokio::time::sleep(Duration::from_secs(60)).await;
            status
        }

        fn uploads(uploads: UploadLimit) -> Router {
            Router::new()
                .route("/invoices", post(read))
                .route(
                    "/accounts/{id}/statements/{month}",
                    post(read_with_its_own_pace),
                )
                .route("/payroll/imports", post(read_then_work))
                .route("/contracts/{id}/attachments", post(read))
                .layer(axum::middleware::from_fn_with_state(uploads, limit))
                .layer(axum::middleware::from_fn_with_state(
                    UploadLimit::media(),
                    limit,
                ))
                .layer(axum::middleware::from_fn_with_state(
                    Timeouts::new(),
                    timeout::limit,
                ))
        }

        fn stops() -> Body {
            Body::from_stream(
                stream::iter([Ok::<_, std::io::Error>("part")]).chain(stream::pending()),
            )
        }

        fn arrives_after(wait: Duration) -> Body {
            Body::from_stream(stream::once(async move {
                tokio::time::sleep(wait).await;
                Ok::<_, std::io::Error>("file")
            }))
        }

        async fn send(router: &Router, caller: CallerKind, path: &str, body: Body) -> Response {
            let mut request = post_to(path).map(|_| body);
            request.extensions_mut().insert(Caller::new(None, caller));
            router.clone().oneshot(request).await.unwrap()
        }

        async fn sends_a_file(router: &Router, caller: CallerKind) -> StatusCode {
            send(router, caller, "/invoices", Body::from("file"))
                .await
                .status()
        }

        fn person() -> CallerKind {
            CallerKind::User(Uuid::now_v7())
        }

        #[tokio::test(start_paused = true)]
        async fn a_spent_budget_refuses_the_next_before_its_body_and_others_still_send() {
            let router = uploads(UploadLimit::new());
            for caller in [person(), CallerKind::Integration(Uuid::now_v7())] {
                for _ in 0..10 {
                    let response = send(&router, caller, "/invoices", stops()).await;
                    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
                }
                let was_read = Arc::new(AtomicBool::new(false));
                let flag = Arc::clone(&was_read);
                let body = Body::from_stream(stream::once(async move {
                    flag.store(true, Ordering::SeqCst);
                    Ok::<_, std::io::Error>("file")
                }));

                let refused = send(&router, caller, "/invoices", body).await;

                assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
                assert_eq!(refused.headers()[RETRY_AFTER], "600");
                let bytes = to_bytes(refused.into_body(), usize::MAX).await.unwrap();
                assert_eq!(
                    serde_json::from_slice::<Value>(&bytes).unwrap(),
                    json!({ "error": {
                        "code": "too_many_requests",
                        "message": "Muitas tentativas. Tente novamente mais tarde."
                    } })
                );
                assert!(!was_read.load(Ordering::SeqCst));
                assert_eq!(sends_a_file(&router, person()).await, StatusCode::CREATED);
            }
        }

        #[tokio::test(start_paused = true)]
        async fn a_whole_body_that_came_late_is_charged() {
            let router = uploads(UploadLimit::new());
            let caller = person();
            for _ in 0..11 {
                let response = send(&router, caller, "/invoices", arrives_after(LATE)).await;
                assert_eq!(response.status(), StatusCode::CREATED);
            }

            let next = sends_a_file(&router, caller).await;
            assert_eq!(next, StatusCode::TOO_MANY_REQUESTS);
        }

        #[tokio::test(start_paused = true)]
        async fn a_body_cut_by_the_pace_of_its_route_is_charged() {
            let router = uploads(UploadLimit::new());
            let caller = person();
            for _ in 0..15 {
                let response = send(&router, caller, STATEMENT, stops()).await;
                assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
            }

            let next = sends_a_file(&router, caller).await;
            assert_eq!(next, StatusCode::TOO_MANY_REQUESTS);
        }

        #[tokio::test(start_paused = true)]
        async fn a_client_that_leaves_while_the_server_waits_is_charged() {
            let router = uploads(UploadLimit::new());
            let caller = person();
            for _ in 0..11 {
                let left = send(&router, caller, "/invoices", stops());
                assert!(tokio::time::timeout(LATE, left).await.is_err());
            }

            let next = sends_a_file(&router, caller).await;
            assert_eq!(next, StatusCode::TOO_MANY_REQUESTS);
        }

        #[tokio::test(start_paused = true)]
        async fn fast_refused_and_busy_uploads_charge_nothing() {
            let upload_limit = UploadLimit::with_slots(1);
            let router = uploads(upload_limit.clone());
            let caller = person();
            for _ in 0..10 {
                send(&router, caller, "/invoices", arrives_after(LATE)).await;
            }

            for _ in 0..10 {
                assert_eq!(sends_a_file(&router, caller).await, StatusCode::CREATED);
                let refused = send(&router, caller, "/invoices", Body::empty()).await;
                assert_eq!(refused.status(), StatusCode::FORBIDDEN);
                let held = Arc::clone(&upload_limit.slots).try_acquire_owned().unwrap();
                let busy = sends_a_file(&router, caller).await;
                assert_eq!(busy, StatusCode::SERVICE_UNAVAILABLE);
                drop(held);
            }

            assert_eq!(sends_a_file(&router, caller).await, StatusCode::CREATED);
        }

        #[tokio::test(start_paused = true)]
        async fn the_work_of_the_server_charges_nothing_even_when_the_page_is_closed() {
            let router = uploads(UploadLimit::new());
            let caller = person();
            for _ in 0..12 {
                let closed = send(&router, caller, "/payroll/imports", Body::from("file"));
                let closed = tokio::time::timeout(Duration::from_secs(40), closed).await;
                assert!(closed.is_err());
                let whole = send(&router, caller, "/payroll/imports", Body::from("file")).await;
                assert_eq!(whole.status(), StatusCode::CREATED);
            }

            assert_eq!(sends_a_file(&router, caller).await, StatusCode::CREATED);
        }

        #[tokio::test(start_paused = true)]
        async fn a_second_upload_is_not_refused_while_one_runs() {
            let router = uploads(UploadLimit::new());
            let caller = person();
            for _ in 0..10 {
                send(&router, caller, "/invoices", arrives_after(LATE)).await;
            }

            let (first, second) =
                tokio::join!(send(&router, caller, "/invoices", stops()), async {
                    tokio::time::sleep(LATE).await;
                    sends_a_file(&router, caller).await
                });

            assert_eq!(first.status(), StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(second, StatusCode::CREATED);
            let next = sends_a_file(&router, caller).await;
            assert_eq!(next, StatusCode::TOO_MANY_REQUESTS);
        }

        #[tokio::test(start_paused = true)]
        async fn only_the_eight_slots_have_the_budget() {
            let router = uploads(UploadLimit::new());
            let caller = person();
            for _ in 0..11 {
                let path = "/contracts/1/attachments";
                let response = send(&router, caller, path, stops()).await;
                assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
            }

            assert!(
                UploadLimit::parts(&crate::middleware::upload_meter::METER)
                    .waiting
                    .is_none()
            );
            assert_eq!(sends_a_file(&router, caller).await, StatusCode::CREATED);
        }
    }

    #[test]
    fn the_server_takes_at_most_eight_uploads_at_once() {
        assert_eq!(UploadLimit::new().slots.available_permits(), 8);
    }

    #[test]
    fn the_held_bodies_of_payroll_and_of_the_tasks_files_count_and_other_routes_do_not() {
        let uploads = UploadLimit::new();
        let media = UploadLimit::media();
        let id = "0192f1c2-7a3b-7c4d-8e5f-60718293a4b5";

        assert_eq!((uploads.per_caller, uploads.per_company), (2, 4));
        for path in [
            "/payroll/imports".to_string(),
            format!("/payroll/runs/{id}/documents"),
            format!("/tasks/{id}/files"),
            format!("/purchase-requests/{id}/quotes/{id}/files"),
        ] {
            assert!((uploads.applies)(&Method::POST, &path), "{path}");
            assert!(!(media.applies)(&Method::POST, &path), "{path}");
        }
        for (method, path) in [
            (Method::GET, format!("/payroll/runs/{id}/documents")),
            (Method::DELETE, format!("/payroll/runs/{id}/documents/{id}")),
            (Method::POST, format!("/payroll/runs/{id}/documents/{id}")),
            (Method::POST, "/payroll/runs//documents".to_string()),
            (Method::POST, format!("/payroll/imports/{id}/commit")),
            (Method::GET, format!("/payroll/documents/{id}/file")),
        ] {
            assert!(!(uploads.applies)(&method, &path), "{method} {path}");
        }
    }

    #[test]
    fn photos_and_videos_count_on_their_own_with_16_at_once_2_per_caller_and_6_per_company() {
        let media = UploadLimit::media();

        assert_eq!(media.slots.available_permits(), 16);
        assert_eq!(media.per_caller, 2);
        assert_eq!(media.per_company, 6);
        assert!((media.applies)(
            &Method::POST,
            "/observations/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/attachments"
        ));
        assert!((media.applies)(
            &Method::POST,
            "/contracts/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/attachments"
        ));
        assert!((media.applies)(
            &Method::POST,
            "/partner-contracts/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/attachments"
        ));
        assert!((media.applies)(
            &Method::POST,
            "/service-contracts/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/attachments"
        ));
        assert!(!(media.applies)(
            &Method::GET,
            "/service-contracts/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/attachments"
        ));
        assert!(!(media.applies)(
            &Method::POST,
            "/service-contracts/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/tickets"
        ));
        assert!((media.applies)(
            &Method::POST,
            "/invoice-imports/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/files"
        ));
        assert!(!(media.applies)(
            &Method::PATCH,
            "/invoice-imports/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/files"
        ));
        for path in [
            "/documents",
            "/documents/xml-preview",
            "/documents/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/replace",
        ] {
            assert!((media.applies)(&Method::POST, path), "{path}");
            assert!(!(media.applies)(&Method::GET, path), "{path}");
        }
        assert!(!(media.applies)(
            &Method::POST,
            "/documents/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/links"
        ));
        assert!(!(media.applies)(&Method::POST, "/invoices"));
        assert!(!(UploadLimit::new().applies)(
            &Method::POST,
            "/observations/1/attachments"
        ));
    }

    #[tokio::test]
    async fn photo_uploads_beyond_their_limit_answer_503_busy_while_invoices_still_pass() {
        let media = UploadLimit::of(is_media_upload, 1, 2, 6);
        let release = Arc::new(Semaphore::new(0));
        let held = {
            let release = Arc::clone(&release);
            move || {
                let release = Arc::clone(&release);
                async move {
                    release.acquire().await.unwrap().forget();
                    "ok"
                }
            }
        };
        let router = Router::new()
            .route("/observations/{id}/attachments", post(held))
            .route("/invoices", post(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(media.clone(), limit));
        let first = tokio::spawn(
            router
                .clone()
                .oneshot(post_to("/observations/1/attachments")),
        );
        wait_until_taken(&media, 1, 1).await;

        let busy = router
            .clone()
            .oneshot(post_to("/observations/2/attachments"))
            .await
            .unwrap();
        let invoice = router.clone().oneshot(post_to("/invoices")).await.unwrap();

        assert_eq!(busy.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = to_bytes(busy.into_body(), usize::MAX).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap()["error"]["code"],
            "busy"
        );
        assert_eq!(invoice.status(), StatusCode::OK);
        release.add_permits(1);
        assert_eq!(first.await.unwrap().unwrap().status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn an_upload_dropped_by_the_timeout_frees_its_slot() {
        let upload_limit = UploadLimit::with_slots(1);
        let release = Arc::new(Semaphore::new(0));
        let router = router(upload_limit.clone(), Arc::clone(&release));

        let cut = tokio::time::timeout(
            Duration::from_millis(100),
            router.clone().oneshot(post_to("/invoices")),
        )
        .await;

        assert!(cut.is_err());
        assert_eq!(upload_limit.slots.available_permits(), 1);
    }

    #[tokio::test]
    async fn only_the_two_upload_routes_take_a_slot() {
        let upload_limit = UploadLimit::with_slots(1);
        let router = Router::new()
            .route(
                "/invoices",
                post(|| async { "ok" })
                    .get(|| async { "ok" })
                    .patch(|| async { "ok" }),
            )
            .route("/invoices/issue", post(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(
                upload_limit.clone(),
                limit,
            ));
        let held = Arc::clone(&upload_limit.slots).try_acquire_owned().unwrap();

        for (method, path) in [
            (Method::GET, "/invoices"),
            (Method::PATCH, "/invoices"),
            (Method::POST, "/invoices/issue"),
        ] {
            let request = Request::builder()
                .method(method.clone())
                .uri(path)
                .body(Body::empty())
                .unwrap();

            let response = router.clone().oneshot(request).await.unwrap();

            assert_eq!(response.status(), StatusCode::OK, "{method} {path}");
        }
        drop(held);
    }

    mod over_the_wire {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::{TcpListener, TcpStream};

        use super::*;

        async fn serve_one_slot() -> (std::net::SocketAddr, UploadLimit) {
            let upload_limit = UploadLimit::with_slots(1);
            let router = Router::new()
                .route(
                    "/invoices",
                    post(|body: axum::body::Bytes| async move { body.len().to_string() }),
                )
                .layer(axum::middleware::from_fn_with_state(
                    upload_limit.clone(),
                    limit,
                ));
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            tokio::spawn(crate::server::serve(
                listener,
                router,
                Duration::from_secs(30),
                Duration::from_secs(5),
                std::future::pending::<()>(),
            ));
            (address, upload_limit)
        }

        async fn start_upload(address: std::net::SocketAddr) -> TcpStream {
            let mut stream = TcpStream::connect(address).await.unwrap();
            stream
                .write_all(
                    b"POST /invoices HTTP/1.1\r\nHost: api\r\nContent-Length: 7000000\r\n\r\nabc",
                )
                .await
                .unwrap();
            stream
        }

        async fn answer_of(stream: &mut TcpStream) -> String {
            let mut answer = Vec::new();
            let closed =
                tokio::time::timeout(Duration::from_secs(20), stream.read_to_end(&mut answer))
                    .await;
            assert!(matches!(closed, Ok(Ok(_))), "the connection stayed open");
            String::from_utf8_lossy(&answer).into_owned()
        }

        #[tokio::test]
        async fn a_busy_answer_comes_without_waiting_for_the_body_and_closes_the_connection() {
            let (address, upload_limit) = serve_one_slot().await;
            let _holder = start_upload(address).await;
            wait_until_taken(&upload_limit, 1, 1).await;
            let started = std::time::Instant::now();

            let mut refused = start_upload(address).await;
            let answer = answer_of(&mut refused).await;

            assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
            assert!(answer.contains("\"code\":\"busy\""), "{answer}");
            assert!(started.elapsed() < Duration::from_secs(15));
        }

        #[tokio::test]
        async fn a_client_that_leaves_in_the_middle_of_an_upload_frees_the_slot() {
            let (address, upload_limit) = serve_one_slot().await;
            let holder = start_upload(address).await;
            wait_until_taken(&upload_limit, 1, 1).await;

            drop(holder);

            wait_until_free(&upload_limit).await;
            let mut next = TcpStream::connect(address).await.unwrap();
            next.write_all(
                b"POST /invoices HTTP/1.1\r\nHost: api\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
            )
            .await
            .unwrap();
            let answer = answer_of(&mut next).await;
            assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        }

        async fn wait_until_free(upload_limit: &UploadLimit) {
            for _ in 0..2000 {
                if upload_limit.slots.available_permits() == 1 {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            panic!("the slot was never freed");
        }
    }

    mod per_caller {
        use super::*;

        fn post_as(path: &str, caller: CallerKind) -> Request {
            let mut request = post_to(path);
            request.extensions_mut().insert(Caller::new(None, caller));
            request
        }

        #[tokio::test]
        async fn one_caller_holds_at_most_two_uploads_and_others_still_get_slots() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let ana = CallerKind::User(Uuid::now_v7());
            let held = [
                tokio::spawn(router.clone().oneshot(post_as("/invoices", ana))),
                tokio::spawn(
                    router
                        .clone()
                        .oneshot(post_as("/fiscal-profile/certificate", ana)),
                ),
            ];
            wait_until_taken(&upload_limit, 2, 8).await;

            let third = router
                .clone()
                .oneshot(post_as("/invoices", ana))
                .await
                .unwrap();
            let bruno = tokio::spawn(
                router
                    .clone()
                    .oneshot(post_as("/invoices", CallerKind::User(Uuid::now_v7()))),
            );
            wait_until_taken(&upload_limit, 3, 8).await;

            assert_eq!(third.status(), StatusCode::SERVICE_UNAVAILABLE);
            let bytes = to_bytes(third.into_body(), usize::MAX).await.unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap()["error"]["code"],
                "busy"
            );
            release.add_permits(3);
            for upload in held {
                assert_eq!(upload.await.unwrap().unwrap().status(), StatusCode::OK);
            }
            assert_eq!(bruno.await.unwrap().unwrap().status(), StatusCode::OK);
        }

        #[tokio::test]
        async fn an_integration_key_is_capped_like_a_user() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let key = CallerKind::Integration(Uuid::now_v7());
            let held = [
                tokio::spawn(router.clone().oneshot(post_as("/invoices", key))),
                tokio::spawn(router.clone().oneshot(post_as("/invoices", key))),
            ];
            wait_until_taken(&upload_limit, 2, 8).await;

            let third = router
                .clone()
                .oneshot(post_as("/invoices", key))
                .await
                .unwrap();

            assert_eq!(third.status(), StatusCode::SERVICE_UNAVAILABLE);
            release.add_permits(2);
            for upload in held {
                upload.await.unwrap().unwrap();
            }
        }

        #[tokio::test]
        async fn a_finished_upload_gives_the_caller_its_slot_back() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(2));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let ana = CallerKind::User(Uuid::now_v7());
            router
                .clone()
                .oneshot(post_as("/invoices", ana))
                .await
                .unwrap();
            router
                .clone()
                .oneshot(post_as("/invoices", ana))
                .await
                .unwrap();
            release.add_permits(1);

            let again = router
                .clone()
                .oneshot(post_as("/invoices", ana))
                .await
                .unwrap();

            assert_eq!(again.status(), StatusCode::OK);
            assert!(upload_limit.by_caller.lock().unwrap().is_empty());
        }

        #[tokio::test]
        async fn a_caller_refused_by_the_full_server_keeps_no_caller_slot() {
            let upload_limit = UploadLimit::with_slots(1);
            let held = Arc::clone(&upload_limit.slots).try_acquire_owned().unwrap();
            let router = router(upload_limit.clone(), Arc::new(Semaphore::new(0)));

            let refused = router
                .clone()
                .oneshot(post_as("/invoices", CallerKind::User(Uuid::now_v7())))
                .await
                .unwrap();

            assert_eq!(refused.status(), StatusCode::SERVICE_UNAVAILABLE);
            assert!(upload_limit.by_caller.lock().unwrap().is_empty());
            drop(held);
        }

        #[tokio::test]
        async fn anonymous_requests_count_only_toward_the_whole_server() {
            let upload_limit = UploadLimit::with_slots(4);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let held: Vec<_> = (0..4)
                .map(|_| {
                    tokio::spawn(
                        router
                            .clone()
                            .oneshot(post_as("/invoices", CallerKind::Anonymous)),
                    )
                })
                .collect();
            wait_until_taken(&upload_limit, 4, 4).await;

            let fifth = router
                .clone()
                .oneshot(post_as("/invoices", CallerKind::Anonymous))
                .await
                .unwrap();

            assert_eq!(fifth.status(), StatusCode::SERVICE_UNAVAILABLE);
            assert!(upload_limit.by_caller.lock().unwrap().is_empty());
            release.add_permits(4);
            for upload in held {
                assert_eq!(upload.await.unwrap().unwrap().status(), StatusCode::OK);
            }
        }

        #[tokio::test]
        async fn a_request_without_a_caller_counts_only_toward_the_whole_server() {
            let upload_limit = UploadLimit::with_slots(3);
            let release = Arc::new(Semaphore::new(5));
            let router = router(upload_limit.clone(), Arc::clone(&release));

            for _ in 0..5 {
                let response = router.clone().oneshot(post_to("/invoices")).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
            }

            assert!(upload_limit.by_caller.lock().unwrap().is_empty());
        }

        #[tokio::test]
        async fn an_upload_dropped_by_the_timeout_gives_the_caller_its_slot_back() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let ana = CallerKind::User(Uuid::now_v7());

            let cut = tokio::time::timeout(
                Duration::from_millis(100),
                router.clone().oneshot(post_as("/invoices", ana)),
            )
            .await;

            assert!(cut.is_err());
            assert!(upload_limit.by_caller.lock().unwrap().is_empty());
            assert_eq!(upload_limit.slots.available_permits(), 8);
        }

        #[tokio::test]
        async fn at_the_same_moment_exactly_two_of_one_callers_uploads_get_in() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let ana = CallerKind::User(Uuid::now_v7());
            let attempts: Vec<_> = (0..16)
                .map(|_| tokio::spawn(router.clone().oneshot(post_as("/invoices", ana))))
                .collect();
            wait_until_taken(&upload_limit, 2, 8).await;
            let mut busy = 0;
            let mut waiting = Vec::new();
            for attempt in attempts {
                if attempt.is_finished() {
                    assert_eq!(
                        attempt.await.unwrap().unwrap().status(),
                        StatusCode::SERVICE_UNAVAILABLE
                    );
                    busy += 1;
                } else {
                    waiting.push(attempt);
                }
            }

            assert_eq!(busy, 14);
            assert_eq!(waiting.len(), 2);
            assert_eq!(
                upload_limit
                    .by_caller
                    .lock()
                    .unwrap()
                    .values()
                    .sum::<usize>(),
                2
            );
            release.add_permits(2);
            for attempt in waiting {
                assert_eq!(attempt.await.unwrap().unwrap().status(), StatusCode::OK);
            }
            assert!(upload_limit.by_caller.lock().unwrap().is_empty());
        }

        #[tokio::test]
        async fn a_thousand_different_callers_leave_nothing_behind() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(1000));
            let router = router(upload_limit.clone(), Arc::clone(&release));

            for _ in 0..1000 {
                let response = router
                    .clone()
                    .oneshot(post_as("/invoices", CallerKind::User(Uuid::now_v7())))
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::OK);
            }

            assert!(upload_limit.by_caller.lock().unwrap().is_empty());
        }

        #[test]
        fn each_caller_holds_at_most_two_uploads_at_once() {
            assert_eq!(UploadLimit::new().per_caller, 2);
        }
    }

    mod per_company {
        use std::collections::BTreeSet;

        use super::*;

        fn post_by_key(path: &str, company_id: Uuid) -> Request {
            let key_id = Uuid::now_v7();
            let mut request = post_to(path);
            request
                .extensions_mut()
                .insert(Caller::new(None, CallerKind::Integration(key_id)));
            request.extensions_mut().insert(Actor::integration(
                None,
                key_id,
                company_id,
                BTreeSet::new(),
            ));
            request
        }

        fn post_by_member(path: &str, company_id: Uuid) -> Request {
            let user_id = Uuid::now_v7();
            let mut request = post_to(path);
            request
                .extensions_mut()
                .insert(Caller::new(None, CallerKind::User(user_id)));
            request.extensions_mut().insert(Actor::user(
                None,
                user_id,
                company_id,
                true,
                BTreeSet::new(),
            ));
            request
        }

        #[tokio::test]
        async fn one_company_holds_at_most_four_uploads_whatever_its_keys_and_members() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let company = Uuid::now_v7();
            let held = [
                tokio::spawn(router.clone().oneshot(post_by_key("/invoices", company))),
                tokio::spawn(router.clone().oneshot(post_by_key("/invoices", company))),
                tokio::spawn(router.clone().oneshot(post_by_member("/invoices", company))),
                tokio::spawn(
                    router
                        .clone()
                        .oneshot(post_by_member("/fiscal-profile/certificate", company)),
                ),
            ];
            wait_until_taken(&upload_limit, 4, 8).await;

            let fifth_key = router
                .clone()
                .oneshot(post_by_key("/invoices", company))
                .await
                .unwrap();
            let fifth_member = router
                .clone()
                .oneshot(post_by_member("/fiscal-profile/certificate", company))
                .await
                .unwrap();

            for refused in [fifth_key, fifth_member] {
                assert_eq!(refused.status(), StatusCode::SERVICE_UNAVAILABLE);
                let bytes = to_bytes(refused.into_body(), usize::MAX).await.unwrap();
                assert_eq!(
                    serde_json::from_slice::<Value>(&bytes).unwrap()["error"]["code"],
                    "busy"
                );
            }
            assert_eq!(upload_limit.slots.available_permits(), 4);
            release.add_permits(4);
            for upload in held {
                assert_eq!(upload.await.unwrap().unwrap().status(), StatusCode::OK);
            }
        }

        #[tokio::test]
        async fn another_company_still_gets_the_free_slots() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let busy_company = Uuid::now_v7();
            let mut held = Vec::new();
            for _ in 0..4 {
                held.push(tokio::spawn(
                    router
                        .clone()
                        .oneshot(post_by_key("/invoices", busy_company)),
                ));
            }
            wait_until_taken(&upload_limit, 4, 8).await;

            let other = tokio::spawn(
                router
                    .clone()
                    .oneshot(post_by_key("/invoices", Uuid::now_v7())),
            );
            wait_until_taken(&upload_limit, 5, 8).await;

            release.add_permits(5);
            assert_eq!(other.await.unwrap().unwrap().status(), StatusCode::OK);
            for upload in held {
                upload.await.unwrap().unwrap();
            }
        }

        #[tokio::test]
        async fn refused_and_finished_uploads_leave_no_company_slot_behind() {
            let upload_limit = UploadLimit::with_slots(1);
            let release = Arc::new(Semaphore::new(1));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let company = Uuid::now_v7();
            let held = Arc::clone(&upload_limit.slots).try_acquire_owned().unwrap();

            let refused = router
                .clone()
                .oneshot(post_by_key("/invoices", company))
                .await
                .unwrap();
            drop(held);
            let finished = router
                .clone()
                .oneshot(post_by_key("/invoices", company))
                .await
                .unwrap();

            assert_eq!(refused.status(), StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(finished.status(), StatusCode::OK);
            assert!(upload_limit.by_company.lock().unwrap().is_empty());
            assert!(upload_limit.by_caller.lock().unwrap().is_empty());
        }

        #[tokio::test]
        async fn a_request_without_a_company_counts_only_toward_the_server() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let mut held = Vec::new();
            for _ in 0..5 {
                let mut request = post_to("/invoices");
                request
                    .extensions_mut()
                    .insert(Caller::new(None, CallerKind::User(Uuid::now_v7())));
                held.push(tokio::spawn(router.clone().oneshot(request)));
            }

            wait_until_taken(&upload_limit, 5, 8).await;

            assert!(upload_limit.by_company.lock().unwrap().is_empty());
            release.add_permits(5);
            for upload in held {
                assert_eq!(upload.await.unwrap().unwrap().status(), StatusCode::OK);
            }
        }

        async fn start_uploads(
            router: &Router,
            count: usize,
            make: impl Fn() -> Request,
        ) -> Vec<tokio::task::JoinHandle<Result<Response, std::convert::Infallible>>> {
            (0..count)
                .map(|_| tokio::spawn(router.clone().oneshot(make())))
                .collect()
        }

        fn post_by(path: &str, user_id: Uuid, company_id: Uuid) -> Request {
            let mut request = post_to(path);
            request
                .extensions_mut()
                .insert(Caller::new(None, CallerKind::User(user_id)));
            request.extensions_mut().insert(Actor::user(
                None,
                user_id,
                company_id,
                true,
                BTreeSet::new(),
            ));
            request
        }

        async fn status_of(router: &Router, request: Request) -> StatusCode {
            router.clone().oneshot(request).await.unwrap().status()
        }

        #[tokio::test]
        async fn two_companies_with_four_each_fill_the_server_and_a_third_company_is_busy() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let (first, second, third) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
            let mut held = start_uploads(&router, 4, || post_by_key("/invoices", first)).await;
            held.extend(start_uploads(&router, 4, || post_by_key("/invoices", second)).await);
            wait_until_taken(&upload_limit, 8, 8).await;

            let first_fifth = status_of(&router, post_by_key("/invoices", first)).await;
            let second_fifth = status_of(&router, post_by_key("/invoices", second)).await;
            let third_company = status_of(&router, post_by_key("/invoices", third)).await;

            assert_eq!(first_fifth, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(second_fifth, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(third_company, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(upload_limit.slots.available_permits(), 0);
            assert_eq!(upload_limit.by_company.lock().unwrap().len(), 2);
            release.add_permits(8);
            for upload in held {
                assert_eq!(upload.await.unwrap().unwrap().status(), StatusCode::OK);
            }
            assert!(upload_limit.by_company.lock().unwrap().is_empty());
            assert!(upload_limit.by_caller.lock().unwrap().is_empty());
        }

        #[tokio::test]
        async fn three_members_of_one_company_get_two_two_and_then_the_company_is_full() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let company = Uuid::now_v7();
            let (ana, bruno, carla) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
            let mut held = start_uploads(&router, 2, || post_by("/invoices", ana, company)).await;
            held.extend(start_uploads(&router, 2, || post_by("/invoices", bruno, company)).await);
            wait_until_taken(&upload_limit, 4, 8).await;

            let ana_third = status_of(&router, post_by("/invoices", ana, company)).await;
            let carla_first = status_of(&router, post_by("/invoices", carla, company)).await;
            let carla_elsewhere = tokio::spawn(router.clone().oneshot(post_by(
                "/invoices",
                carla,
                Uuid::now_v7(),
            )));
            wait_until_taken(&upload_limit, 5, 8).await;

            assert_eq!(ana_third, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(carla_first, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(upload_limit.by_caller.lock().unwrap().get(&carla), Some(&1));
            release.add_permits(5);
            assert_eq!(
                carla_elsewhere.await.unwrap().unwrap().status(),
                StatusCode::OK
            );
            for upload in held {
                assert_eq!(upload.await.unwrap().unwrap().status(), StatusCode::OK);
            }
        }

        #[tokio::test]
        async fn a_user_of_two_companies_has_two_uploads_in_all_not_two_in_each() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let (farm, mill) = (Uuid::now_v7(), Uuid::now_v7());
            let ana = Uuid::now_v7();
            let held = vec![
                tokio::spawn(router.clone().oneshot(post_by("/invoices", ana, farm))),
                tokio::spawn(router.clone().oneshot(post_by("/invoices", ana, mill))),
            ];
            wait_until_taken(&upload_limit, 2, 8).await;

            let third_in_farm = status_of(&router, post_by("/invoices", ana, farm)).await;
            let third_in_mill = status_of(&router, post_by("/invoices", ana, mill)).await;

            assert_eq!(third_in_farm, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(third_in_mill, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(upload_limit.by_company.lock().unwrap().len(), 2);
            release.add_permits(2);
            for upload in held {
                assert_eq!(upload.await.unwrap().unwrap().status(), StatusCode::OK);
            }
        }

        #[tokio::test]
        async fn a_refusal_by_the_company_leaves_no_slot_of_the_caller_or_the_server() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let company = Uuid::now_v7();
            let held = start_uploads(&router, 4, || post_by_key("/invoices", company)).await;
            wait_until_taken(&upload_limit, 4, 8).await;
            let carla = Uuid::now_v7();

            for _ in 0..10 {
                let refused = status_of(&router, post_by("/invoices", carla, company)).await;
                assert_eq!(refused, StatusCode::SERVICE_UNAVAILABLE);
            }

            assert_eq!(upload_limit.slots.available_permits(), 4);
            assert!(upload_limit.by_caller.lock().unwrap().get(&carla).is_none());
            assert_eq!(
                upload_limit.by_company.lock().unwrap().get(&company),
                Some(&4)
            );
            release.add_permits(4);
            for upload in held {
                upload.await.unwrap().unwrap();
            }
        }

        #[tokio::test]
        async fn an_upload_dropped_by_the_timeout_gives_back_its_caller_company_and_server_slots() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let company = Uuid::now_v7();

            let cut = tokio::time::timeout(
                Duration::from_millis(100),
                router
                    .clone()
                    .oneshot(post_by("/invoices", Uuid::now_v7(), company)),
            )
            .await;

            assert!(cut.is_err());
            assert!(upload_limit.by_company.lock().unwrap().is_empty());
            assert!(upload_limit.by_caller.lock().unwrap().is_empty());
            assert_eq!(upload_limit.slots.available_permits(), 8);
        }

        #[tokio::test]
        async fn a_system_or_caller_without_an_actor_never_takes_a_company_slot() {
            let upload_limit = UploadLimit::with_slots(8);
            let release = Arc::new(Semaphore::new(0));
            let router = router(upload_limit.clone(), Arc::clone(&release));
            let held = start_uploads(&router, 3, || {
                let mut request = post_to("/invoices");
                request
                    .extensions_mut()
                    .insert(Caller::new(None, CallerKind::Integration(Uuid::now_v7())));
                request
            })
            .await;
            wait_until_taken(&upload_limit, 3, 8).await;

            assert!(upload_limit.by_company.lock().unwrap().is_empty());
            assert_eq!(upload_limit.by_caller.lock().unwrap().len(), 3);
            release.add_permits(3);
            for upload in held {
                upload.await.unwrap().unwrap();
            }
        }

        mod over_the_wire {
            use axum::middleware::{Next, from_fn};
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            use tokio::net::{TcpListener, TcpStream};

            use super::*;

            async fn as_member_of(mut request: Request, next: Next) -> Response {
                let (user, company) = (Uuid::from_u128(1), Uuid::from_u128(2));
                request
                    .extensions_mut()
                    .insert(Caller::new(None, CallerKind::User(user)));
                request.extensions_mut().insert(Actor::user(
                    None,
                    user,
                    company,
                    true,
                    BTreeSet::new(),
                ));
                next.run(request).await
            }

            async fn serve_with_a_company() -> (std::net::SocketAddr, UploadLimit) {
                let upload_limit = UploadLimit::with_slots(8);
                let router = Router::new()
                    .route(
                        "/invoices",
                        axum::routing::post(|body: axum::body::Bytes| async move {
                            body.len().to_string()
                        }),
                    )
                    .layer(axum::middleware::from_fn_with_state(
                        upload_limit.clone(),
                        limit,
                    ))
                    .layer(from_fn(as_member_of));
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let address = listener.local_addr().unwrap();
                tokio::spawn(crate::server::serve(
                    listener,
                    router,
                    Duration::from_secs(30),
                    Duration::from_secs(5),
                    std::future::pending::<()>(),
                ));
                (address, upload_limit)
            }

            async fn start_upload(address: std::net::SocketAddr) -> TcpStream {
                let mut stream = TcpStream::connect(address).await.unwrap();
                stream
                    .write_all(
                        b"POST /invoices HTTP/1.1\r\nHost: api\r\nContent-Length: 7000000\r\n\r\nabc",
                    )
                    .await
                    .unwrap();
                stream
            }

            async fn wait_for(upload_limit: &UploadLimit, uploads: usize) {
                for _ in 0..2000 {
                    let held: usize = upload_limit.by_company.lock().unwrap().values().sum();
                    if held == uploads {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                panic!("the company never reached {uploads} uploads");
            }

            #[tokio::test]
            async fn a_client_that_leaves_gives_back_the_caller_and_the_company_slot() {
                let (address, upload_limit) = serve_with_a_company().await;
                let first = start_upload(address).await;
                let second = start_upload(address).await;
                wait_for(&upload_limit, 2).await;
                let mut refused = start_upload(address).await;
                let mut answer = Vec::new();
                tokio::time::timeout(Duration::from_secs(20), refused.read_to_end(&mut answer))
                    .await
                    .unwrap()
                    .unwrap();
                assert!(String::from_utf8_lossy(&answer).starts_with("HTTP/1.1 503"));

                drop(first);
                drop(second);

                wait_for(&upload_limit, 0).await;
                assert!(upload_limit.by_caller.lock().unwrap().is_empty());
                assert_eq!(upload_limit.slots.available_permits(), 8);
                let _again = start_upload(address).await;
                wait_for(&upload_limit, 1).await;
            }
        }

        #[test]
        fn each_company_holds_at_most_four_uploads_at_once() {
            assert_eq!(UploadLimit::new().per_company, 4);
        }
    }
}
