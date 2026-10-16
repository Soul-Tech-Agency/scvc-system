use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;
use shared_kernel::http::error_response;
use shared_kernel::{Caller, CallerKind};
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::middleware::timeout::is_upload;

const MAX_UPLOADS: usize = 8;
const MAX_UPLOADS_PER_CALLER: usize = 2;

#[derive(Clone)]
pub struct UploadLimit {
    slots: Arc<Semaphore>,
    per_caller: usize,
    by_caller: Arc<Mutex<HashMap<Uuid, usize>>>,
}

struct CallerSlot {
    caller: Uuid,
    by_caller: Arc<Mutex<HashMap<Uuid, usize>>>,
}

impl Drop for CallerSlot {
    fn drop(&mut self) {
        let mut by_caller = self
            .by_caller
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(uploads) = by_caller.get_mut(&self.caller) {
            *uploads = uploads.saturating_sub(1);
            if *uploads == 0 {
                by_caller.remove(&self.caller);
            }
        }
    }
}

impl UploadLimit {
    pub fn new() -> Self {
        Self::with_slots(MAX_UPLOADS)
    }

    fn with_slots(slots: usize) -> Self {
        Self {
            slots: Arc::new(Semaphore::new(slots)),
            per_caller: MAX_UPLOADS_PER_CALLER,
            by_caller: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn caller_slot(&self, caller: Uuid) -> Option<CallerSlot> {
        let mut by_caller = self
            .by_caller
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let uploads = by_caller.entry(caller).or_insert(0);
        if *uploads >= self.per_caller {
            return None;
        }
        *uploads += 1;
        Some(CallerSlot {
            caller,
            by_caller: Arc::clone(&self.by_caller),
        })
    }
}

fn caller_id(request: &Request) -> Option<Uuid> {
    match request.extensions().get::<Caller>().map(Caller::kind) {
        Some(CallerKind::User(id) | CallerKind::Integration(id)) => Some(*id),
        _ => None,
    }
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
    if !is_upload(request.method(), request.uri().path()) {
        return next.run(request).await;
    }

    let _caller_slot = match caller_id(&request) {
        Some(caller) => match upload_limit.caller_slot(caller) {
            Some(slot) => Some(slot),
            None => return busy(),
        },
        None => None,
    };
    match Arc::clone(&upload_limit.slots).try_acquire_owned() {
        Ok(_slot) => next.run(request).await,
        Err(_) => busy(),
    }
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

    #[test]
    fn the_server_takes_at_most_eight_uploads_at_once() {
        assert_eq!(UploadLimit::new().slots.available_permits(), 8);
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
}
